//! Whom the tool may ask, held to: the targets its template names.
//!
//! The civilization makes a request of whoever it is asked to, so it is
//! here that a request reaches nobody but the targets.
//!
//! The rules:
//!
//! 1. **A request goes to targets only.** Made of every target, it is
//!    made of exactly those: of everyone only where every kind is `all`.
//! 2. **Naming one that is no target is a refusal**, for good, that says
//!    which: nobody is asked. A record is a target where the targets name
//!    it, or a tag it carries. A tag may be named where the targets name
//!    it, or its whole kind.
//! 3. **A tag stays a tag.** The civilization reads it for as long as the
//!    request is out, so one that comes to carry it later has the request
//!    too. A whole kind, where another kind is not whole, is everyone of
//!    it at the time, since a request can't say one whole kind.
//! 4. **Nothing is read but what the targets name**, and nothing at all
//!    where what they name settles it. No list is asked for without a
//!    filter but one of a kind that is `all`.
//! 5. **A name is read once**, as the request is first made: what is kept,
//!    and made again, names the agent by its template and index.
//! 6. **All of it is asked again each time a request is made again**, so
//!    one no longer a target ends the request.

use std::collections::HashSet;
use std::fmt::Display;
use std::hash::Hash;

use diverge_sdk::civilization::endpoints::requests::create::client::request::{Only, To};
use diverge_sdk::civilization::endpoints::{accounts::list::client::request::Filter as AccountFilter, agents::list::client::request::Filter as AgentFilter, tools::list::client::request::Filter as ToolFilter};
use diverge_sdk::civilization::key::{self, exact};
use diverge_sdk::civilization::reference;
use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::shared::Identity;

use crate::arguments::{Accounts, Agents, All, Kind, Targets, Tools};
use crate::ask::{Account, Ask, LISTED, Listed, Named, NotListed, Owned, Refused};

/// Why each list is asked for: whom the agent may ask, whether one it
/// names is among them, and everyone a request goes to.
const LISTING: &str = "Listing whom the agent that has this Requests may ask, as its template names them";
const CHECKING: &str = "Checking that whom the agent that has this Requests wants to ask is among those its template lets it ask";
const GATHERING: &str = "Reading everyone a request goes to: this Requests' template lets its agent ask all of them, and the agent is asking";

/// The three kinds, each as the targets name it.
struct Kinds {
    accounts: Kind<Accounts>,
    agents: Kind<Agents>,
    tools: Kind<Tools>,
}

impl Kinds {
    fn of(targets: &Targets) -> Kinds {
        match targets {
            Targets::All(_) => Kinds { accounts: Kind::All(All::All), agents: Kind::All(All::All), tools: Kind::All(All::All) },
            Targets::Only(only) => Kinds { accounts: only.accounts.clone(), agents: only.agents.clone(), tools: only.tools.clone() },
        }
    }
}

/// The lists that together hold every target of a kind: one of the whole
/// kind, or one for each way it is named that names any. Rule 4.
fn account_filters(kind: &Kind<Accounts>) -> Vec<AccountFilter> {
    match kind {
        Kind::All(_) => vec![AccountFilter::default()],
        Kind::Some(Accounts { identities, tags }) => {
            let named = (!identities.is_empty()).then(|| AccountFilter { identities: identities.clone(), ..Default::default() });
            let tagged = (!tags.is_empty()).then(|| AccountFilter { any_tags: tags.clone(), ..Default::default() });
            named.into_iter().chain(tagged).collect()
        }
    }
}

fn agent_filters(kind: &Kind<Agents>) -> Vec<AgentFilter> {
    match kind {
        Kind::All(_) => vec![AgentFilter::default()],
        Kind::Some(Agents { instances, tags }) => {
            let named = (!instances.is_empty()).then(|| AgentFilter { agents: instances.clone(), ..Default::default() });
            let tagged = (!tags.is_empty()).then(|| AgentFilter { any_tags: tags.clone(), ..Default::default() });
            named.into_iter().chain(tagged).collect()
        }
    }
}

fn tool_filters(kind: &Kind<Tools>) -> Vec<ToolFilter> {
    match kind {
        Kind::All(_) => vec![ToolFilter::default()],
        Kind::Some(Tools { instances, tags }) => {
            let named = (!instances.is_empty()).then(|| ToolFilter { tools: instances.iter().map(exact::Tool::from).collect(), ..Default::default() });
            let tagged = (!tags.is_empty()).then(|| ToolFilter { any_tags: tags.clone(), ..Default::default() });
            named.into_iter().chain(tagged).collect()
        }
    }
}

/// An agent, as a request names it for good.
fn agent(agent: &exact::Agent) -> reference::Agent {
    reference::Agent::TemplateIndex { template: agent.template.clone(), index: agent.index }
}

/// A tool, as a request names it for good.
fn tool(tool: &exact::Tool) -> reference::Tool {
    let owner = match &tool.owner {
        exact::Owner::Agent(owner) => reference::Owner::Agent(agent(owner)),
        exact::Owner::Template => reference::Owner::Template,
    };
    reference::Tool { template: tool.template.clone(), owner }
}

/// What an agent named for good is, or its name.
fn exactly(named: &reference::Agent) -> Result<exact::Agent, &str> {
    match named {
        reference::Agent::Name { name } => Err(name),
        reference::Agent::TemplateIndex { template, index } => Ok(exact::Agent { template: template.clone(), index: *index }),
    }
}

/// What a tool named for good is, or its owner's name.
fn exactly_tool(named: &reference::Tool) -> Result<exact::Tool, &str> {
    let owner = match &named.owner {
        reference::Owner::Agent(owner) => exact::Owner::Agent(exactly(owner)?),
        reference::Owner::Template => exact::Owner::Template,
    };
    Ok(exact::Tool { template: named.template.clone(), owner })
}

impl Named {
    fn key(&self) -> exact::Agent {
        exact::Agent { template: self.template.clone(), index: self.index }
    }
}

impl Owned {
    fn key(&self) -> exact::Tool {
        let owner = match &self.owner {
            key::Owner::Agent(owner) => exact::Owner::Agent(owner.clone().into()),
            key::Owner::Template => exact::Owner::Template,
        };
        exact::Tool { template: self.template.clone(), owner }
    }
}

/// That `what` is no target: rule 2.
fn no_target(what: impl Display) -> Refused {
    Refused::for_good(format!("{what} is not among this tool's targets, and nobody was asked. `list_targets` answers who can be asked"))
}

/// Whether every one of `asked`, tags of a `kind`, may be named: rule 2.
fn tags(asked: &[String], named: &[String], kind: &str) -> Result<(), Refused> {
    match asked.iter().find(|tag| !named.contains(tag)) {
        None => Ok(()),
        Some(tag) if named.is_empty() => Err(Refused::for_good(format!("the {kind} tag {tag:?} is not among this tool's targets, which name no {kind} tag, and nobody was asked. Name each {kind} by itself"))),
        Some(tag) => Err(Refused::for_good(format!("the {kind} tag {tag:?} is not among this tool's targets, and nobody was asked. The {kind} tags it may name are {}", named.iter().map(|tag| format!("{tag:?}")).collect::<Vec<_>>().join(", ")))),
    }
}

/// The lists of one kind as one, each item once, and why any part of it
/// is not there.
fn joined<T, K: Eq + Hash>(kind: &'static str, lists: Vec<Result<Vec<T>, Refused>>, key: impl Fn(&T) -> K, listed: &mut Listed) -> Vec<T> {
    let (mut seen, mut items, mut whys) = (HashSet::new(), Vec::new(), Vec::new());
    for list in lists {
        match list {
            Ok(list) => items.extend(list.into_iter().filter(|item| seen.insert(key(item)))),
            Err(Refused { why, .. }) if !whys.contains(&why) => whys.push(why),
            Err(_) => {}
        }
    }
    listed.not_listed.extend(whys.into_iter().map(|why| NotListed { kind, why }));
    if items.len() > LISTED {
        items.truncate(LISTED);
        listed.more_of.push(kind);
    }
    items
}

impl Ask {
    /// Who can be asked: every target there is, of each kind [`LISTED`]
    /// at most. A kind that could not be listed says why, and the others
    /// are listed all the same.
    pub async fn listed(&self, client: &Client) -> Result<Listed, Refused> {
        let kinds = Kinds::of(self.targets()?);
        // One more than is answered, to know there are more.
        let count = Some(LISTED as u64 + 1);
        let accounts = futures_util::future::join_all(account_filters(&kinds.accounts).into_iter().map(|filter| self.accounts(client, filter, count, LISTING)));
        let agents = futures_util::future::join_all(agent_filters(&kinds.agents).into_iter().map(|filter| self.agents(client, filter, count, LISTING)));
        let tools = futures_util::future::join_all(tool_filters(&kinds.tools).into_iter().map(|filter| self.tools(client, filter, count, LISTING)));
        let (accounts, agents, tools) = tokio::join!(accounts, agents, tools);
        let mut listed = Listed::default();
        listed.accounts = joined("accounts", accounts, |account: &Account| account.identity.clone(), &mut listed);
        listed.agents = joined("agents", agents, Named::key, &mut listed);
        listed.tools = joined("tools", tools, Owned::key, &mut listed);
        Ok(listed)
    }

    /// `to`, with every agent it names by name named by its template and
    /// index: rule 5. A name no target has is refused.
    pub async fn pinned(&self, client: &Client, mut to: Only) -> Result<Only, Refused> {
        let kinds = Kinds::of(self.targets()?);
        for named in &mut to.agents {
            let Err(name) = exactly(named) else { continue };
            let mut found = None;
            for filter in agent_filters(&kinds.agents) {
                let filter = AgentFilter { names: vec![name.to_string()], ..filter };
                found = self.agents(client, filter, None, CHECKING).await?.first().map(Named::key);
                if found.is_some() {
                    break;
                }
            }
            *named = agent(&found.ok_or_else(|| no_target(format!("an agent named {name:?}")))?);
        }
        for named in &mut to.tools {
            let Err(name) = exactly_tool(named) else { continue };
            let mut found = None;
            for filter in tool_filters(&kinds.tools) {
                let filter = ToolFilter { ids: vec![named.template.clone()], owners: vec![named.owner.clone()], ..filter };
                found = self.tools(client, filter, None, CHECKING).await?.first().map(Owned::key);
                if found.is_some() {
                    break;
                }
            }
            *named = tool(&found.ok_or_else(|| no_target(format!("the tool {} of an agent named {name:?}", named.template)))?);
        }
        Ok(to)
    }

    /// Whom a request made of `to` is made of, now: rules 1 to 4.
    /// [`To::All`] is every target.
    pub async fn reached(&self, client: &Client, to: &To) -> Result<To, Refused> {
        let targets = self.targets()?;
        let kinds = Kinds::of(targets);
        match to {
            To::Only(asked) => {
                if *asked == Only::default() {
                    return Err(Refused::for_good("`to` names nobody, and nobody was asked. Leave it out to ask every target"));
                }
                self.checked(client, &kinds, asked).await?;
                Ok(To::Only(asked.clone()))
            }
            To::All => match kinds {
                Kinds { accounts: Kind::All(_), agents: Kind::All(_), tools: Kind::All(_) } => Ok(To::All),
                kinds => self.every(client, kinds).await.map(To::Only),
            },
        }
    }

    /// Every target, where they are not everyone: rules 1 and 3.
    async fn every(&self, client: &Client, kinds: Kinds) -> Result<Only, Refused> {
        let mut only = Only::default();
        match kinds.accounts {
            Kind::All(_) => only.accounts = self.accounts(client, AccountFilter::default(), None, GATHERING).await?.into_iter().map(|account| account.identity).collect(),
            Kind::Some(Accounts { identities, tags }) => (only.accounts, only.account_tags) = (identities, tags),
        }
        match kinds.agents {
            Kind::All(_) => only.agents = self.agents(client, AgentFilter::default(), None, GATHERING).await?.iter().map(|named| agent(&named.key())).collect(),
            Kind::Some(Agents { instances, tags }) => (only.agents, only.agent_tags) = (instances.iter().map(agent).collect(), tags),
        }
        match kinds.tools {
            Kind::All(_) => only.tools = self.tools(client, ToolFilter::default(), None, GATHERING).await?.iter().map(|owned| tool(&owned.key())).collect(),
            Kind::Some(Tools { instances, tags }) => (only.tools, only.tool_tags) = (instances.iter().map(|named| tool(&exact::Tool::from(named))).collect(), tags),
        }
        if only == Only::default() {
            return Err(Refused::for_good("this tool may ask nobody: its targets are nobody there is"));
        }
        Ok(only)
    }

    /// Whether everyone `asked` names is a target: rule 2.
    async fn checked(&self, client: &Client, kinds: &Kinds, asked: &Only) -> Result<(), Refused> {
        if let Kind::Some(named) = &kinds.accounts {
            tags(&asked.account_tags, &named.tags, "account")?;
            let mut others: Vec<Identity> = asked.accounts.iter().filter(|identity| !named.identities.contains(identity)).cloned().collect();
            if !others.is_empty() && !named.tags.is_empty() {
                let filter = AccountFilter { identities: others.clone(), any_tags: named.tags.clone(), ..Default::default() };
                let tagged = self.accounts(client, filter, None, CHECKING).await?;
                others.retain(|identity| !tagged.iter().any(|account| account.identity == *identity));
            }
            if let Some(identity) = others.first() {
                return Err(no_target(format!("the account {:?} of {}", identity.subject, identity.issuer)));
            }
        }
        if let Kind::Some(named) = &kinds.agents {
            tags(&asked.agent_tags, &named.tags, "agent")?;
            let asked = asked.agents.iter().map(|named| exactly(named).map_err(|name| no_target(format!("an agent named {name:?}")))).collect::<Result<Vec<_>, _>>()?;
            let mut others: Vec<exact::Agent> = asked.into_iter().filter(|agent| !named.instances.contains(agent)).collect();
            if !others.is_empty() && !named.tags.is_empty() {
                let filter = AgentFilter { agents: others.clone(), any_tags: named.tags.clone(), ..Default::default() };
                let tagged = self.agents(client, filter, None, CHECKING).await?;
                others.retain(|agent| !tagged.iter().any(|named| named.key() == *agent));
            }
            if let Some(agent) = others.first() {
                return Err(no_target(format!("agent {} of template {}", agent.index, agent.template)));
            }
        }
        if let Kind::Some(named) = &kinds.tools {
            tags(&asked.tool_tags, &named.tags, "tool")?;
            let asked = asked.tools.iter().map(|named| exactly_tool(named).map_err(|name| no_target(format!("a tool of an agent named {name:?}")))).collect::<Result<Vec<_>, _>>()?;
            let instances: Vec<exact::Tool> = named.instances.iter().map(exact::Tool::from).collect();
            let mut others: Vec<exact::Tool> = asked.into_iter().filter(|tool| !instances.contains(tool)).collect();
            if !others.is_empty() && !named.tags.is_empty() {
                let filter = ToolFilter { tools: others.clone(), any_tags: named.tags.clone(), ..Default::default() };
                let tagged = self.tools(client, filter, None, CHECKING).await?;
                others.retain(|tool| !tagged.iter().any(|owned| owned.key() == *tool));
            }
            if let Some(tool) = others.first() {
                return Err(no_target(match &tool.owner {
                    exact::Owner::Template => format!("the shared tool {}", tool.template),
                    exact::Owner::Agent(owner) => format!("the tool {} of agent {} of template {}", tool.template, owner.index, owner.template),
                }));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::{Value, json};

    use super::*;
    use crate::ask::fake::Fake;

    fn identity(subject: &str) -> Value {
        json!({ "issuer": "https://identity.diverge.network", "subject": subject })
    }

    /// Three of each kind: one with no tag, one `oncall`, one `other`.
    async fn civilization() -> Arc<Fake> {
        let fake = Arc::new(Fake::default());
        let tagged = [vec![], vec!["oncall".to_string()], vec!["other".to_string()]];
        *fake.accounts.lock().await = ["alice", "bob", "carol"].iter().zip(&tagged).map(|(name, tags)| Account { identity: serde_json::from_value(identity(name)).expect("an identity"), description: None, connected: false, tags: tags.clone() }).collect();
        *fake.agents.lock().await = ["ann", "ben", "cat"].iter().zip(&tagged).enumerate().map(|(index, (name, tags))| Named { name: Some(name.to_string()), template: "9f2c".to_string(), index: index as u64, tags: tags.clone() }).collect();
        let owner = |index: u64| serde_json::from_value(json!({ "agent": { "template": "9f2c", "index": index, "name": (["ann", "ben"][index as usize]) } })).expect("an owner");
        *fake.tools.lock().await = vec![
            Owned { template: "66cc".to_string(), owner: key::Owner::Template, tags: tagged[0].clone() },
            Owned { template: "77aa".to_string(), owner: owner(0), tags: tagged[1].clone() },
            Owned { template: "77aa".to_string(), owner: owner(1), tags: tagged[2].clone() },
        ];
        fake
    }

    async fn ask(targets: Value) -> (Ask, Arc<Fake>) {
        let fake = civilization().await;
        (Ask::limited(fake.clone(), serde_json::from_value(targets).expect("the targets")), fake)
    }

    fn only(to: Value) -> Only {
        serde_json::from_value(to).expect("a `to`")
    }

    /// What `to` reaches, pinned first, as a request that is made is.
    async fn reached(ask: &Ask, to: Value) -> Result<Value, String> {
        let client = Client::default();
        let to = match to {
            Value::Null => To::All,
            to => To::Only(ask.pinned(&client, only(to)).await?),
        };
        Ok(serde_json::to_value(ask.reached(&client, &to).await?).expect("JSON"))
    }

    fn some(accounts: Value, agents: Value, tools: Value) -> Value {
        json!({ "accounts": accounts, "agents": agents, "tools": tools })
    }

    fn nobody(kind: &str) -> Value {
        json!({ kind: [], "tags": [] })
    }

    /// The targets most of these are held to: one of each kind by itself,
    /// and those tagged `oncall`.
    fn mixed() -> Value {
        some(
            json!({ "identities": [identity("alice")], "tags": ["oncall"] }),
            json!({ "instances": [{ "template": "9f2c", "index": 0 }], "tags": ["oncall"] }),
            json!({ "instances": [{ "template": "66cc" }], "tags": ["oncall"] }),
        )
    }

    #[tokio::test]
    async fn every_target_is_everyone_only_where_everyone_is_a_target() {
        for all in [json!("all"), some(json!("all"), json!("all"), json!("all"))] {
            let (ask, fake) = ask(all).await;
            assert_eq!(reached(&ask, Value::Null).await, Ok(json!("all")));
            assert_eq!(fake.asked().await, 0, "nothing had to be read");
        }
        // Named, they are asked as they are named, and tags as tags.
        let (limited, fake) = ask(mixed()).await;
        assert_eq!(
            reached(&limited, Value::Null).await,
            Ok(json!({ "only": {
                "accounts": [identity("alice")], "account_tags": ["oncall"],
                "agents": [{ "template": "9f2c", "index": 0 }], "agent_tags": ["oncall"],
                "tools": [{ "template": "66cc", "owner": "template" }], "tool_tags": ["oncall"],
            } }))
        );
        assert_eq!(fake.asked().await, 0, "nothing had to be read");
        // One whole kind is everyone of it, and nobody of the others.
        let (accounts, fake) = ask(some(json!("all"), nobody("instances"), nobody("instances"))).await;
        assert_eq!(reached(&accounts, Value::Null).await, Ok(json!({ "only": { "accounts": [identity("alice"), identity("bob"), identity("carol")] } })));
        assert_eq!(fake.asked().await, 1, "only the accounts were read");
        // With no target there is nobody to ask, and nobody is.
        let (none, fake) = ask(some(nobody("identities"), nobody("instances"), nobody("instances"))).await;
        assert!(reached(&none, Value::Null).await.expect_err("refused").contains("may ask nobody"));
        assert_eq!(fake.asked().await, 0);
    }

    #[tokio::test]
    async fn one_that_is_named_is_asked_only_where_it_is_a_target() {
        let (ask, fake) = ask(mixed()).await;
        // Named by the targets, and by a tag it carries.
        for to in [
            json!({ "accounts": [identity("alice")] }),
            json!({ "accounts": [identity("alice"), identity("bob")] }),
            json!({ "account_tags": ["oncall"], "agent_tags": ["oncall"], "tool_tags": ["oncall"] }),
            json!({ "agents": [{ "template": "9f2c", "index": 1 }] }),
            json!({ "tools": [{ "template": "66cc", "owner": "template" }, { "template": "77aa", "owner": { "agent": { "template": "9f2c", "index": 0 } } }] }),
        ] {
            assert_eq!(reached(&ask, to.clone()).await, Ok(json!({ "only": to })));
        }
        // One that is not is refused whole, and says which.
        for (to, which) in [
            (json!({ "accounts": [identity("alice"), identity("carol")] }), "carol"),
            (json!({ "account_tags": ["other"] }), "The account tags it may name are \"oncall\""),
            (json!({ "agents": [{ "template": "9f2c", "index": 2 }] }), "agent 2 of template 9f2c"),
            (json!({ "agents": [{ "name": "cat" }] }), "an agent named \"cat\""),
            (json!({ "agents": [{ "name": "nobody" }] }), "an agent named \"nobody\""),
            (json!({ "agent_tags": ["oncall", "other"] }), "\"other\""),
            (json!({ "tools": [{ "template": "77aa", "owner": "template" }] }), "the shared tool 77aa"),
            (json!({ "tools": [{ "template": "77aa", "owner": { "agent": { "template": "9f2c", "index": 1 } } }] }), "the tool 77aa of agent 1"),
            (json!({ "tools": [{ "template": "77aa", "owner": { "agent": { "name": "ben" } } }] }), "\"ben\""),
            (json!({ "tool_tags": ["other"] }), "\"other\""),
            (json!({}), "names nobody"),
        ] {
            let why = reached(&ask, to.clone()).await.expect_err("refused");
            assert!(why.contains(which) && why.contains("nobody was asked"), "{to}: {why}");
        }
        // Every list asked for was held to the targets.
        assert_eq!(fake.unfiltered().await, 0);
    }

    #[tokio::test]
    async fn an_agent_named_by_name_is_kept_by_template_and_index() {
        let to = json!({ "agents": [{ "name": "ben" }], "tools": [{ "template": "77aa", "owner": { "agent": { "name": "ann" } } }] });
        let pinned = json!({ "only": { "agents": [{ "template": "9f2c", "index": 1 }], "tools": [{ "template": "77aa", "owner": { "agent": { "template": "9f2c", "index": 0 } } }] } });
        for targets in [mixed(), json!("all")] {
            let (ask, _) = ask(targets).await;
            assert_eq!(reached(&ask, to.clone()).await, Ok(pinned.clone()));
        }
    }

    #[tokio::test]
    async fn a_whole_kind_takes_any_of_it_and_reads_nothing() {
        let (ask, fake) = ask(some(json!("all"), nobody("instances"), nobody("instances"))).await;
        for to in [json!({ "accounts": [identity("carol")] }), json!({ "account_tags": ["other"] })] {
            assert_eq!(reached(&ask, to.clone()).await, Ok(json!({ "only": to })));
        }
        assert!(reached(&ask, json!({ "agents": [{ "template": "9f2c", "index": 0 }] })).await.is_err());
        assert!(reached(&ask, json!({ "agent_tags": ["oncall"] })).await.expect_err("refused").contains("name no agent tag"));
        assert_eq!(fake.asked().await, 0);
    }

    #[tokio::test]
    async fn the_targets_are_listed_each_once_and_nobody_else() {
        let (limited, fake) = ask(mixed()).await;
        // Alice is named and tagged too, and is listed once.
        fake.accounts.lock().await[0].tags.push("oncall".to_string());
        let listed = limited.listed(&Client::default()).await.expect("listed");
        assert_eq!(listed.accounts.iter().map(|account| account.identity.subject.as_str()).collect::<Vec<_>>(), ["alice", "bob"]);
        assert_eq!(listed.agents.iter().map(|agent| agent.index).collect::<Vec<_>>(), [0, 1]);
        assert_eq!(listed.tools.iter().map(|tool| tool.template.as_str()).collect::<Vec<_>>(), ["66cc", "77aa"]);
        assert_eq!((fake.asked().await, fake.unfiltered().await), (6, 0));
        // A kind no target is of is not asked for.
        let (accounts, fake) = ask(some(json!("all"), nobody("instances"), nobody("instances"))).await;
        let listed = accounts.listed(&Client::default()).await.expect("listed");
        assert_eq!((listed.accounts.len(), listed.agents.len(), listed.tools.len()), (3, 0, 0));
        assert_eq!(fake.asked().await, 1);
    }

    #[tokio::test]
    async fn a_kind_that_could_not_be_listed_says_why_once() {
        let (ask, fake) = ask(mixed()).await;
        *fake.unlisted.lock().await = Some(("agents", Refused::for_good("not for you")));
        let listed = ask.listed(&Client::default()).await.expect("listed");
        assert_eq!(listed.not_listed, [NotListed { kind: "agents", why: "not for you".to_string() }]);
        assert_eq!((listed.accounts.len(), listed.agents.len(), listed.tools.len()), (2, 0, 2));
        // Where it decides whether one may be asked, that is why it is not.
        assert_eq!(reached(&ask, json!({ "agents": [{ "template": "9f2c", "index": 1 }] })).await, Err("not for you".to_string()));
        assert!(reached(&ask, json!({ "agents": [{ "template": "9f2c", "index": 0 }] })).await.is_ok(), "nothing had to be read");
    }

    #[test]
    fn a_kind_is_kept_to_what_is_listed_at_most() {
        let mut listed = Listed::default();
        assert_eq!(joined("agents", vec![Ok((0..LISTED).collect())], |item| *item, &mut listed).len(), LISTED);
        assert_eq!(joined("accounts", vec![Ok((0..LISTED).collect()), Ok((1..=LISTED).collect())], |item| *item, &mut listed).len(), LISTED);
        assert_eq!(listed.more_of, ["accounts"]);
    }
}
