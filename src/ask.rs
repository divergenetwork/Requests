//! The civilization, as this tool asks of it: a request made, what becomes
//! of it, and who can be asked.
//!
//! The civilization keeps a request for exactly as long as the scope that
//! made it is open, and no longer: it stores none, and gives no way
//! back to one. So a request is made here and its scope is kept open,
//! by a task of its own, for as long as whoever was handed its
//! [`Events`] keeps them.
//!
//! The rules:
//!
//! 1. **A request that is refused is an error, and nothing more.** One
//!    that would go to nobody, or to one that is no target, and one the
//!    authorizer refuses, are refused **for good**: the same request is
//!    not made again. Any other failure, the
//!    civilization's or the connection's, is **for now**.
//! 2. **A request that is made has exactly one end**: its answer, or
//!    why there will be none. Who it reaches is never said: it waits in
//!    the list of everyone it is made of, whether they look or not.
//! 3. **Letting go of the events takes the request back.** The scope
//!    is closed, and the civilization withdraws the request from everyone it
//!    was sent to.
//! 4. **A request goes to this tool's targets, and nobody else**: see
//!    [`targets`](crate::targets). The civilization holds it to nothing,
//!    so each is held to them here, whenever it is made.
//! 5. **An agent is told something by a message**, as a chat message
//!    from anyone is: one that is not running is started by it. It is
//!    always an agent of this civilization's: Requests is each agent's own,
//!    and no other civilization's agent reaches it.
//! 6. **What the authorizer refuses is refused for good**, with what it
//!    said of it. Where it gave no answer, that is a failure, for now.

use std::sync::OnceLock;

use diverge_sdk::civilization::creator::Creator;
use diverge_sdk::civilization::endpoints::agents::message;
use diverge_sdk::civilization::endpoints::requests::create;
use diverge_sdk::civilization::endpoints::requests::create::client::request::To;
use diverge_sdk::civilization::endpoints::{accounts, agents, tools};
use diverge_sdk::civilization::key::{self, Owner};
use diverge_sdk::civilization::reference;
use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::shared::Identity;
use futures_util::StreamExt as _;
use rmcp::model::ContentBlock;
use serde::Serialize;
use tokio::sync::mpsc;

use crate::arguments::Targets;
use crate::civilization::Civilization;

/// Why a request is made of others, and why an agent is messaged.
const ASKING: &str = "The agent that has this Requests is asking this of those it may ask";
const TELLING: &str = "Telling the agent that has this Requests what became of a request it made, which no call of its was waiting for";

/// How many of one kind are listed at most.
pub const LISTED: usize = 500;

/// What becomes of a request, once it is made: rule 2.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// It was answered: the end.
    Responded {
        /// The answer: its content, in order, as it was written.
        response: Vec<ContentBlock>,
        /// Who answered.
        from: Creator,
    },
    /// It ended with no answer, and why: the end.
    Ended(String),
}

/// What becomes of one request, as it happens: rules 2 and 3.
pub type Events = mpsc::UnboundedReceiver<Event>;

/// Why a request was not made: rule 1.
#[derive(Debug, Clone, PartialEq)]
pub struct Refused {
    /// Why, as an agent reads it.
    pub why: String,
    /// Whether the same request made again is refused again.
    pub for_good: bool,
}

impl Refused {
    /// Refused by the civilization: made again, it is refused again.
    pub fn for_good(why: impl Into<String>) -> Refused {
        Refused { why: why.into(), for_good: true }
    }

    /// A failure, which made again may not be.
    pub fn for_now(why: impl Into<String>) -> Refused {
        Refused { why: why.into(), for_good: false }
    }
}

/// The authorizer refused `what`, and what it said of it, if anything:
/// rule 6.
fn unauthorized(what: &str, why: Option<String>) -> Refused {
    let why = why.map(|why| format!(": {why}")).unwrap_or_default();
    Refused::for_good(format!("this Requests is not authorized to {what}{why}"))
}

/// The authorizer gave no answer about `what`, and why: rule 6.
fn unanswered(what: &str, why: impl std::fmt::Display) -> Refused {
    Refused::for_now(format!("whether this Requests may {what} could not be asked of its authorizer: {why}"))
}

impl From<Refused> for String {
    /// Why, and no more.
    fn from(refused: Refused) -> String {
        refused.why
    }
}

/// An account that can be asked.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Account {
    /// What it is asked by: an item of `to.accounts`.
    pub identity: Identity,
    /// What it is described as, where it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Whether a client is connected as it now.
    pub connected: bool,
    /// Its tags: each one that `to.account_tags` may name.
    pub tags: Vec<String>,
}

/// An agent that can be asked.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Named {
    /// Its name, where it has one: `{"name": …}` asks it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its template, by id: with `index`, what asks one with no name.
    pub template: String,
    /// Which of its template's it is.
    pub index: u64,
    /// Its tags.
    pub tags: Vec<String>,
}

/// A tool that can be asked.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Owned {
    /// Its tool template, by id.
    pub template: String,
    /// Whose it is: with `template`, what asks it.
    pub owner: Owner,
    /// Its tags.
    pub tags: Vec<String>,
}

/// Who can be asked, by kind.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Listed {
    /// The accounts.
    pub accounts: Vec<Account>,
    /// The agents.
    pub agents: Vec<Named>,
    /// The tools.
    pub tools: Vec<Owned>,
    /// The kinds of which there are more than the [`LISTED`] answered.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more_of: Vec<&'static str>,
    /// The kinds that could not be listed, or not whole, and why.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_listed: Vec<NotListed>,
}

/// Why a kind could not be listed.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NotListed {
    /// The kind.
    pub kind: &'static str,
    /// Why.
    pub why: String,
}

/// What a request is asked of: the civilization, or in a test, a fake.
#[derive(Default)]
pub struct Ask {
    /// The civilization, over the connection kept.
    civilization: Civilization,
    /// Whom the tool may ask: its template's, once it is registered.
    targets: OnceLock<Targets>,
    /// A fake, which a test plays the civilization's part through: asked in
    /// the civilization's place, where there is one.
    #[cfg(test)]
    fake: Option<std::sync::Arc<fake::Fake>>,
}

/// One kind, as the civilization lists it: every item the request's
/// filter matches when the list is asked for, each read by `$read`.
macro_rules! listed {
    ($ask:expr, $client:expr, $kind:ident, $what:literal, $request:expr, $read:expr) => {{
        let request = $request;
        let opened = $ask
            .civilization
            .open($client, $what, |handle| {
                let request = request.clone();
                async move { $kind::list::client::execute::execute(&handle, &request).await }
            })
            .await;
        // Let go at the end of this, the list is no longer watched.
        let (mut stream, _cancel) = opened.map_err(Refused::for_now)?;
        let mut items = Vec::new();
        let doing = concat!("list ", $what);
        loop {
            use $kind::list::server::response::Frame;
            match stream.next().await {
                Some(Ok(Frame::Added(item))) => items.push($read(item)),
                Some(Ok(Frame::Listed)) => break Ok(items),
                Some(Ok(Frame::Unauthorized)) => break Err(unauthorized(doing, None)),
                Some(Ok(Frame::UnauthorizedWithMessage(why))) => break Err(unauthorized(doing, Some(why))),
                Some(Ok(Frame::UnauthorizedWithError(error))) => break Err(unanswered(doing, error.0)),
                Some(Ok(Frame::Error(error))) => break Err(Refused::for_now(format!("the civilization could not list {}: {}", $what, error.0))),
                Some(Ok(Frame::Changed(_) | Frame::Removed(_))) => {}
                Some(Err(error)) => break Err(Refused::for_now(format!("the civilization did not finish listing {}: {error}", $what))),
                None => break Err(Refused::for_now(format!("the civilization ended its list of {} before it was whole", $what))),
            }
        }
    }};
}

impl Ask {
    /// Hold every request to `targets`, from now on. Whether they were
    /// not set before: they are set once.
    pub fn register(&self, targets: Targets) -> bool {
        self.targets.set(targets).is_ok()
    }

    /// Whom the tool may ask.
    pub fn targets(&self) -> Result<&Targets, Refused> {
        self.targets.get().ok_or_else(|| Refused::for_now("this tool is not registered yet"))
    }

    /// Make a request, `request` its text, of `to`, that takes an
    /// answer where it is `respondable`: rules 1 to 4. [`To::All`] is
    /// every target.
    pub async fn create(&self, client: &Client, request: String, to: To, respondable: bool) -> Result<Events, Refused> {
        // Rule 4.
        let to = self.reached(client, &to).await?;
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.create(request, to, respondable).await;
        }
        let civilization = &self.civilization;
        let frame = create::client::request::Frame { justification: Some(ASKING.to_string()), request: vec![ContentBlock::text(request)], respondable, to, relay: None };
        let (mut stream, cancel) = civilization
            .open(client, "the request", |handle| {
                let frame = frame.clone();
                async move { create::client::execute::execute(&handle, &frame).await }
            })
            .await
            .map_err(Refused::for_now)?;
        // Rule 1: made, or refused, is what the civilization says first.
        match stream.next().await {
            Some(Ok(create::server::response::Frame::Created(_))) => {}
            Some(Ok(create::server::response::Frame::Unauthorized)) => return Err(unauthorized("make this request", None)),
            Some(Ok(create::server::response::Frame::UnauthorizedWithMessage(why))) => return Err(unauthorized("make this request", Some(why))),
            Some(Ok(create::server::response::Frame::UnauthorizedWithError(error))) => return Err(unanswered("make this request", error.0)),
            Some(Ok(create::server::response::Frame::NoRecipient)) => return Err(Refused::for_good("the request would go to nobody: nobody it is made of is there. `list_targets` answers who can be asked")),
            Some(Ok(create::server::response::Frame::Error(error))) => return Err(Refused::for_now(format!("the civilization could not make the request: {}", error.0))),
            Some(Ok(_)) => return Err(Refused::for_now("the civilization answered a request with something other than whether it was made")),
            Some(Err(error)) => return Err(Refused::for_now(format!("the civilization did not say whether the request was made: {error}"))),
            None => return Err(Refused::for_now("the civilization ended the request before it was made")),
        }
        let (events, kept) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            // The scope is open for as long as this holds the stream.
            let _cancel = cancel;
            loop {
                let event = tokio::select! {
                    // Rule 3: nobody has the events, and the stream is let go.
                    () = events.closed() => return,
                    frame = stream.next() => match frame {
                        Some(Ok(create::server::response::Frame::Responded(responded))) => Event::Responded { response: responded.response, from: responded.from },
                        Some(Ok(create::server::response::Frame::Error(error))) => Event::Ended(format!("the civilization failed: {}", error.0)),
                        Some(Ok(_)) => continue,
                        Some(Err(error)) => Event::Ended(format!("the connection to the civilization was lost: {error}")),
                        None => Event::Ended("the civilization let the request go".to_string()),
                    },
                };
                // Rule 2: the one end.
                let _ = events.send(event);
                return;
            }
        });
        Ok(kept)
    }

    /// Tell `agent` the `text`, as a message to it: rule 5.
    pub async fn tell(&self, client: &Client, agent: &key::Agent, text: String) -> Result<(), String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            fake.told.lock().await.push((agent.clone(), text));
            return Ok(());
        }
        let request = message::client::request::Frame {
            justification: Some(TELLING.to_string()),
            agent: reference::Agent::TemplateIndex { template: agent.template.clone(), index: agent.index },
            message: message::client::request::Message::Chat { content: vec![ContentBlock::text(text)] },
            watch: None,
            relay: None,
        };
        let answered = self
            .civilization
            .open(client, "the message", |handle| {
                let request = request.clone();
                async move { message::client::execute::execute(&handle, &request).await }
            })
            .await?;
        match answered {
            message::server::response::Frame::Delivered => Ok(()),
            other => Err(format!("the civilization did not deliver the message: {}", serde_json::to_string(&other).unwrap_or_default())),
        }
    }

    /// The accounts `filter` matches, `count` at most, asked for to do
    /// what `justification` says.
    pub async fn accounts(&self, client: &Client, filter: accounts::list::client::request::Filter, count: Option<u64>, justification: &str) -> Result<Vec<Account>, Refused> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.list_accounts(&filter).await;
        }
        listed!(self, client, accounts, "accounts", accounts::list::client::request::Frame { justification: Some(justification.to_string()), relay: None, filter, count }, |account: accounts::list::server::response::Account| Account {
            identity: account.identity,
            description: account.description,
            connected: account.connected,
            tags: account.tags,
        })
    }

    /// The agents `filter` matches, as [`accounts`](Self::accounts).
    pub async fn agents(&self, client: &Client, filter: agents::list::client::request::Filter, count: Option<u64>, justification: &str) -> Result<Vec<Named>, Refused> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.list_agents(&filter).await;
        }
        listed!(self, client, agents, "agents", agents::list::client::request::Frame { justification: Some(justification.to_string()), relay: None, filter, count }, |agent: agents::list::server::response::Agent| Named {
            name: agent.name,
            template: agent.template,
            index: agent.index,
            tags: agent.tags,
        })
    }

    /// The tools `filter` matches, as [`accounts`](Self::accounts).
    pub async fn tools(&self, client: &Client, filter: tools::list::client::request::Filter, count: Option<u64>, justification: &str) -> Result<Vec<Owned>, Refused> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.list_tools(&filter).await;
        }
        listed!(self, client, tools, "tools", tools::list::client::request::Frame { justification: Some(justification.to_string()), relay: None, filter, arguments: false, count }, |tool: tools::list::server::response::Listed| Owned {
            template: tool.id,
            owner: tool.owner,
            tags: tool.tags,
        })
    }
}

/// The civilization's part, played by a test.
#[cfg(test)]
pub mod fake {
    use std::collections::VecDeque;

    use tokio::sync::Mutex;

    use super::*;

    /// One request the fake was asked to make.
    pub struct Made {
        /// Its text.
        pub request: String,
        /// Whom it was made of.
        pub to: To,
        /// Whether it takes an answer.
        pub respondable: bool,
        /// Where the test says what becomes of it. `closed()` says the
        /// request was taken back.
        pub events: mpsc::UnboundedSender<Event>,
    }

    /// A civilization that makes every request it is not told to refuse, and
    /// says of each only what the test has it say.
    #[derive(Default)]
    pub struct Fake {
        /// Every request made, in order.
        pub made: Mutex<Vec<Made>>,
        /// What the next requests are refused with, in order: one
        /// each, until there are none.
        pub refusals: Mutex<VecDeque<Refused>>,
        /// The accounts, agents and tools there are.
        pub accounts: Mutex<Vec<Account>>,
        pub agents: Mutex<Vec<Named>>,
        pub tools: Mutex<Vec<Owned>>,
        /// A kind that is not listed, and why.
        pub unlisted: Mutex<Option<(&'static str, Refused)>>,
        /// Every list asked for: whether it had a filter.
        pub lists: Mutex<Vec<bool>>,
        /// Every agent told something, and what, in order.
        pub told: Mutex<Vec<(key::Agent, String)>>,
    }

    impl Ask {
        /// What asks `fake`, and no civilization, and may ask everyone.
        pub fn of(fake: std::sync::Arc<Fake>) -> Ask {
            Ask::limited(fake, Targets::All(crate::arguments::All::All))
        }

        /// What asks `fake`, and may ask `targets`.
        pub fn limited(fake: std::sync::Arc<Fake>, targets: Targets) -> Ask {
            Ask { fake: Some(fake), targets: targets.into(), ..Ask::default() }
        }
    }

    /// Whether a filter's `any_tags` lets through what is `carried`.
    fn tagged(any_tags: &[String], carried: &[String]) -> bool {
        any_tags.is_empty() || any_tags.iter().any(|tag| carried.contains(tag))
    }

    impl Fake {
        /// Make a request, or refuse it.
        pub async fn create(&self, request: String, to: To, respondable: bool) -> Result<Events, Refused> {
            if let Some(refused) = self.refusals.lock().await.pop_front() {
                return Err(refused);
            }
            let (events, kept) = mpsc::unbounded_channel();
            self.made.lock().await.push(Made { request, to, respondable, events });
            Ok(kept)
        }

        /// A list of `kind` asked for, `filtered` or not.
        async fn listing(&self, kind: &'static str, filtered: bool) -> Result<(), Refused> {
            self.lists.lock().await.push(filtered);
            match &*self.unlisted.lock().await {
                Some((unlisted, why)) if *unlisted == kind => Err(why.clone()),
                _ => Ok(()),
            }
        }

        /// The accounts `filter` matches, by what this tool filters by.
        pub async fn list_accounts(&self, filter: &accounts::list::client::request::Filter) -> Result<Vec<Account>, Refused> {
            self.listing("accounts", *filter != Default::default()).await?;
            let passes = |account: &&Account| (filter.identities.is_empty() || filter.identities.contains(&account.identity)) && tagged(&filter.any_tags, &account.tags);
            Ok(self.accounts.lock().await.iter().filter(passes).cloned().collect())
        }

        /// The agents `filter` matches, by what this tool filters by.
        pub async fn list_agents(&self, filter: &agents::list::client::request::Filter) -> Result<Vec<Named>, Refused> {
            self.listing("agents", *filter != Default::default()).await?;
            let named = |agent: &Named| filter.agents.is_empty() || filter.agents.iter().any(|key| key.template == agent.template && key.index == agent.index);
            let passes = |agent: &&Named| named(agent) && (filter.names.is_empty() || agent.name.as_ref().is_some_and(|name| filter.names.contains(name))) && tagged(&filter.any_tags, &agent.tags);
            Ok(self.agents.lock().await.iter().filter(passes).cloned().collect())
        }

        /// The tools `filter` matches, by what this tool filters by.
        pub async fn list_tools(&self, filter: &tools::list::client::request::Filter) -> Result<Vec<Owned>, Refused> {
            use diverge_sdk::civilization::key::exact;
            self.listing("tools", *filter != Default::default()).await?;
            let named = |tool: &Owned, key: &exact::Tool| {
                key.template == tool.template
                    && match (&key.owner, &tool.owner) {
                        (exact::Owner::Template, Owner::Template) => true,
                        (exact::Owner::Agent(key), Owner::Agent(owner)) => key.template == owner.template && key.index == owner.index,
                        _ => false,
                    }
            };
            let owned = |tool: &Owned, owner: &reference::Owner| match (owner, &tool.owner) {
                (reference::Owner::Agent(reference::Agent::Name { name }), Owner::Agent(owner)) => owner.name.as_ref() == Some(name),
                _ => false,
            };
            let passes = |tool: &&Owned| {
                (filter.tools.is_empty() || filter.tools.iter().any(|key| named(tool, key)))
                    && (filter.ids.is_empty() || filter.ids.contains(&tool.template))
                    && (filter.owners.is_empty() || filter.owners.iter().any(|owner| owned(tool, owner)))
                    && tagged(&filter.any_tags, &tool.tags)
            };
            Ok(self.tools.lock().await.iter().filter(passes).cloned().collect())
        }

        /// How many lists were asked for.
        pub async fn asked(&self) -> usize {
            self.lists.lock().await.len()
        }

        /// How many lists were asked for with no filter: of all there is.
        pub async fn unfiltered(&self) -> usize {
            self.lists.lock().await.iter().filter(|filtered| !**filtered).count()
        }

        /// Refuse the next request with `refused`, after those that are
        /// to be refused already.
        pub async fn refuse(&self, refused: Refused) {
            self.refusals.lock().await.push_back(refused);
        }

        /// How many requests were made.
        pub async fn count(&self) -> usize {
            self.made.lock().await.len()
        }

        /// Say what becomes of the request made `at`th.
        pub async fn say(&self, at: usize, event: Event) {
            let made = self.made.lock().await;
            made[at].events.send(event).expect("the request is still followed");
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn who_can_be_asked_is_stated_as_a_request_names_them() {
        let targets = Listed {
            accounts: vec![Account { identity: Identity { issuer: "https://identity.diverge.network".to_string(), subject: "ronald.alice".to_string() }, description: None, connected: true, tags: vec!["oncall".to_string()] }],
            agents: vec![Named { name: Some("helper".to_string()), template: "9f2c".to_string(), index: 3, tags: Vec::new() }],
            tools: vec![Owned { template: "77aa".to_string(), owner: Owner::Template, tags: Vec::new() }],
            ..Listed::default()
        };
        assert_eq!(
            serde_json::to_value(&targets).expect("JSON"),
            json!({
                "accounts": [{ "identity": { "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }, "connected": true, "tags": ["oncall"] }],
                "agents": [{ "name": "helper", "template": "9f2c", "index": 3, "tags": [] }],
                "tools": [{ "template": "77aa", "owner": "template", "tags": [] }],
            })
        );
        // What is stated of each is what `to` takes of it.
        let only: create::client::request::Only = serde_json::from_value(json!({ "accounts": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }], "agents": [{ "name": "helper" }, { "template": "9f2c", "index": 3 }], "tools": [{ "template": "77aa", "owner": "template" }] })).expect("a request's `to`");
        assert_eq!((only.accounts.len(), only.agents.len(), only.tools.len()), (1, 2, 1));
    }

    #[test]
    fn a_clean_refusal_is_for_good_and_no_answer_is_for_now() {
        assert_eq!(unauthorized("list agents", None), Refused::for_good("this Requests is not authorized to list agents"));
        assert_eq!(unauthorized("make this request", Some("ask later".to_string())), Refused::for_good("this Requests is not authorized to make this request: ask later"));
        assert!(!unanswered("list agents", "it is gone").for_good);
    }
}
