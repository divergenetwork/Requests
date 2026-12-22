//! The daemon, as this tool asks of it: a request made, what becomes
//! of it, and who can be asked.
//!
//! The daemon keeps a request for exactly as long as the scope that
//! made it is open, and no longer: it stores none, and gives no way
//! back to one. So a request is made here and its scope is kept open,
//! by a task of its own, for as long as whoever was handed its
//! [`Events`] keeps them.
//!
//! The rules:
//!
//! 1. **A request that is refused is an error, and nothing more.** The
//!    daemon refuses one that would go to nobody, and one from a tool
//!    that may ask nobody: those are refused **for good**, since the
//!    same request made again is refused again. Any other failure, the
//!    daemon's or the connection's, is **for now**.
//! 2. **A request that is made has exactly one end**: its answer, or
//!    why there will be none. Who it reaches is never said: it waits in
//!    the list of everyone it is made of, whether they look or not.
//! 3. **Letting go of the events takes the request back.** The scope
//!    is closed, and the daemon withdraws the request from everyone it
//!    was sent to.
//! 4. **Who can be asked is what the daemon lists**, of each kind, to
//!    this tool: what its targets reach, and nothing else. A kind no
//!    target is of lists nothing.
//! 5. **An agent is told something by a message**, as a chat message
//!    from anyone is: one that is not running is started by it. An
//!    agent of another daemon's, which uses this tool over a connect its
//!    daemon holds for it, is told over that connect: by the account
//!    the connect is, and the agent's template and index there.

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::daemon::creator::Creator;
use diverge_sdk::daemon::endpoints::requests::create;
use diverge_sdk::daemon::endpoints::requests::create::client::request::To;
use diverge_sdk::daemon::endpoints::agents::message;
use diverge_sdk::daemon::endpoints::{accounts, agents, tools};
use diverge_sdk::daemon::key::{self, Owner};
use diverge_sdk::daemon::reference;
use diverge_sdk::shared::Identity;
use diverge_sdk::shared::mcp::attestation::ConnectedAgent;
use futures_util::StreamExt as _;
use rmcp::model::ContentBlock;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::daemon::Daemon;

/// How many of one kind are listed at most.
pub const LISTED: usize = 500;

/// Who made a request, and is told where its answer comes while no
/// call of theirs waits: rule 5. Kept as JSON, an agent of this
/// daemon's as its key alone, so that what an earlier version kept
/// reads as that.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Asker {
    /// An agent of another daemon's, using this tool over a connect its
    /// daemon holds for it.
    Remote {
        /// The account the connect is.
        account: message::client::request::Account,
        /// The agent, by its template and index on its own daemon.
        agent: ConnectedAgent,
    },
    /// An agent of this daemon's.
    Local(key::Agent),
}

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
    /// Refused by the daemon: made again, it is refused again.
    pub fn for_good(why: impl Into<String>) -> Refused {
        Refused { why: why.into(), for_good: true }
    }

    /// A failure, which made again may not be.
    pub fn for_now(why: impl Into<String>) -> Refused {
        Refused { why: why.into(), for_good: false }
    }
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

/// Who can be asked, by kind: rule 4.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Targets {
    /// The accounts.
    pub accounts: Vec<Account>,
    /// The agents.
    pub agents: Vec<Named>,
    /// The tools.
    pub tools: Vec<Owned>,
    /// The kinds of which there are more than the [`LISTED`] answered.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more_of: Vec<&'static str>,
}

/// What a request is asked of: the daemon, or in a test, a fake.
#[derive(Default)]
pub struct Ask {
    /// The daemon, over the connection kept.
    daemon: Daemon,
    /// A fake, which a test plays the daemon's part through: asked in
    /// the daemon's place, where there is one.
    #[cfg(test)]
    fake: Option<std::sync::Arc<fake::Fake>>,
}

/// One kind, as the daemon lists it to this tool: every item it has
/// when the list is asked for, each read by `$read`. Rule 4: a list
/// that is forbidden is one no target is of, and is empty.
macro_rules! listed {
    ($daemon:expr, $client:expr, $kind:ident, $what:literal, $request:expr, $read:expr) => {{
        let request = $request;
        let opened = $daemon
            .open($client, $what, |handle| {
                let request = request.clone();
                async move { $kind::list::client::execute::execute(&handle, &request).await }
            })
            .await;
        match opened {
            Err(why) => Err(why),
            // Let go at the end of this, the list is no longer watched.
            Ok((mut stream, _cancel)) => {
                let mut items = Vec::new();
                loop {
                    match stream.next().await {
                        Some(Ok($kind::list::server::response::Frame::Added(item))) => items.push($read(item)),
                        Some(Ok($kind::list::server::response::Frame::Listed)) => break Ok(items),
                        Some(Ok($kind::list::server::response::Frame::Forbidden)) => break Ok(Vec::new()),
                        Some(Ok($kind::list::server::response::Frame::Error(error))) => break Err(format!("the daemon could not list {}: {}", $what, error.0)),
                        Some(Ok(_)) => {}
                        Some(Err(error)) => break Err(format!("the daemon did not finish listing {}: {error}", $what)),
                        None => break Err(format!("the daemon ended its list of {} before it was whole", $what)),
                    }
                }
            }
        }
    }};
}

/// `items`, kept to [`LISTED`], and `kind` noted where there were more.
fn kept<T>(mut items: Vec<T>, kind: &'static str, more_of: &mut Vec<&'static str>) -> Vec<T> {
    if items.len() > LISTED {
        items.truncate(LISTED);
        more_of.push(kind);
    }
    items
}

impl Ask {
    /// Make a request, `request` its text, of `to`, that takes an
    /// answer where it is `respondable`: rules 1 to 3.
    pub async fn create(&self, client: &Client, request: String, to: To, respondable: bool) -> Result<Events, Refused> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.create(request, to, respondable).await;
        }
        let daemon = &self.daemon;
        let frame = create::client::request::Frame { request: vec![ContentBlock::text(request)], respondable, to, relay: None, via: None };
        let (mut stream, cancel) = daemon
            .open(client, "the request", |handle| {
                let frame = frame.clone();
                async move { create::client::execute::execute(&handle, &frame).await }
            })
            .await
            .map_err(Refused::for_now)?;
        // Rule 1: made, or refused, is what the daemon says first.
        match stream.next().await {
            Some(Ok(create::server::response::Frame::Created(_))) => {}
            Some(Ok(create::server::response::Frame::Forbidden)) => return Err(Refused::for_good("this tool may ask nobody: its template names no target")),
            Some(Ok(create::server::response::Frame::NoRecipient)) => return Err(Refused::for_good("the request would go to nobody: nobody it is made of is among this tool's targets. `list_targets` answers who can be asked")),
            Some(Ok(create::server::response::Frame::Error(error))) => return Err(Refused::for_now(format!("the daemon could not make the request: {}", error.0))),
            Some(Ok(_)) => return Err(Refused::for_now("the daemon answered a request with something other than whether it was made")),
            Some(Err(error)) => return Err(Refused::for_now(format!("the daemon did not say whether the request was made: {error}"))),
            None => return Err(Refused::for_now("the daemon ended the request before it was made")),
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
                        Some(Ok(create::server::response::Frame::Error(error))) => Event::Ended(format!("the daemon failed: {}", error.0)),
                        Some(Ok(_)) => continue,
                        Some(Err(error)) => Event::Ended(format!("the connection to the daemon was lost: {error}")),
                        None => Event::Ended("the daemon let the request go".to_string()),
                    },
                };
                // Rule 2: the one end.
                let _ = events.send(event);
                return;
            }
        });
        Ok(kept)
    }

    /// Tell `asker` the `text`, as a message to it: rule 5.
    pub async fn tell(&self, client: &Client, asker: &Asker, text: String) -> Result<(), String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            fake.told.lock().await.push((asker.clone(), text));
            return Ok(());
        }
        let (agent, account) = match asker {
            Asker::Local(agent) => (reference::Agent::TemplateIndex { template: agent.template.clone(), index: agent.index }, None),
            Asker::Remote { account, agent } => (reference::Agent::TemplateIndex { template: agent.template.clone(), index: agent.index }, Some(account.clone())),
        };
        let request = message::client::request::Frame {
            agent,
            account,
            message: message::client::request::Message::Chat { content: vec![ContentBlock::text(text)] },
            watch: None,
            relay: None,
            via: None,
        };
        let answered = self
            .daemon
            .open(client, "the message", |handle| {
                let request = request.clone();
                async move { message::client::execute::execute(&handle, &request).await }
            })
            .await?;
        match answered {
            message::server::response::Frame::Delivered => Ok(()),
            message::server::response::Frame::NotConnected => Err("the agent's daemon holds no connect to this tool for it now".to_string()),
            other => Err(format!("the daemon did not deliver the message: {}", serde_json::to_string(&other).unwrap_or_default())),
        }
    }

    /// Who can be asked: rule 4.
    pub async fn targets(&self, client: &Client) -> Result<Targets, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return Ok(fake.targets.lock().await.clone());
        }
        let daemon = &self.daemon;
        // One more than is answered, to know there are more.
        let count = Some(LISTED as u64 + 1);
        let accounts = async {
            listed!(daemon, client, accounts, "accounts", accounts::list::client::request::Frame { count, ..Default::default() }, |account: accounts::list::server::response::Account| Account {
                identity: account.identity,
                description: account.description,
                connected: account.connected,
                tags: account.tags
            })
        };
        let agents = async { listed!(daemon, client, agents, "agents", agents::list::client::request::Frame { count, ..Default::default() }, |agent: agents::list::server::response::Agent| Named { name: agent.name, template: agent.template, index: agent.index, tags: agent.tags }) };
        let tools = async { listed!(daemon, client, tools, "tools", tools::list::client::request::Frame { count, ..Default::default() }, |tool: tools::list::server::response::Listed| Owned { template: tool.id, owner: tool.owner, tags: tool.tags }) };
        let (accounts, agents, tools) = tokio::join!(accounts, agents, tools);
        let mut more_of = Vec::new();
        Ok(Targets {
            accounts: kept(accounts?, "accounts", &mut more_of),
            agents: kept(agents?, "agents", &mut more_of),
            tools: kept(tools?, "tools", &mut more_of),
            more_of,
        })
    }
}

/// The daemon's part, played by a test.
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

    /// A daemon that makes every request it is not told to refuse, and
    /// says of each only what the test has it say.
    #[derive(Default)]
    pub struct Fake {
        /// Every request made, in order.
        pub made: Mutex<Vec<Made>>,
        /// What the next requests are refused with, in order: one
        /// each, until there are none.
        pub refusals: Mutex<VecDeque<Refused>>,
        /// Who can be asked.
        pub targets: Mutex<Targets>,
        /// Every agent told something, and what, in order.
        pub told: Mutex<Vec<(Asker, String)>>,
    }

    impl Ask {
        /// What asks `fake`, and no daemon.
        pub fn of(fake: std::sync::Arc<Fake>) -> Ask {
            Ask { fake: Some(fake), ..Ask::default() }
        }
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
        let targets = Targets {
            accounts: vec![Account { identity: Identity { issuer: "https://identity.diverge.network".to_string(), subject: "ronald.alice".to_string() }, description: None, connected: true, tags: vec!["oncall".to_string()] }],
            agents: vec![Named { name: Some("helper".to_string()), template: "9f2c".to_string(), index: 3, tags: Vec::new() }],
            tools: vec![Owned { template: "77aa".to_string(), owner: Owner::Template, tags: Vec::new() }],
            more_of: Vec::new(),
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
    fn a_kind_is_kept_to_what_is_listed_at_most() {
        let mut more_of = Vec::new();
        assert_eq!(kept((0..LISTED).collect(), "agents", &mut more_of).len(), LISTED);
        assert_eq!(kept((0..=LISTED).collect(), "accounts", &mut more_of).len(), LISTED);
        assert_eq!(more_of, ["accounts"]);
    }
}
