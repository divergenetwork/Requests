//! The arguments a tool of this image is made with: the `arguments` of
//! its template.

use diverge_sdk::civilization::key::exact;
use diverge_sdk::shared::Identity;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

// Every member is stated here and nowhere else: `--schema` prints this
// type's JSON Schema, which is the `schema` of the image's
// `.diverge/DIVERGE.md`, and `/register` reads the arguments as this
// type. An unknown member is refused, so a misspelled setting is never
// silently ignored.

/// Whom the agent may ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(example = example())]
pub struct Arguments {
    /// Whom the agent may ask: the word `"all"`, or an object that says
    /// which accounts, which agents and which tools.
    pub targets: Targets,
}

/// Everyone, or those an object names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged, expecting = "`targets` is `\"all\"`, or an object of all three of `accounts`, `agents` and `tools`, each of them `\"all\"` or an object of two lists, either of which may be empty: `accounts` has `identities`, each `{\"issuer\":…,\"subject\":…}`, and `tags`; `agents` has `instances`, each `{\"template\":…,\"index\":…}`, and `tags`; `tools` has `instances`, each `{\"template\":…}` with an `owner`, `{\"template\":…,\"index\":…}`, where the tool is one agent's own, and `tags`. An agent is never given by name")]
pub enum Targets {
    /// Every account, agent and tool.
    All(All),
    /// Those of each kind that its member names.
    Only(Only),
}

/// The word `"all"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum All {
    /// Every one there is.
    All,
}

/// Some accounts, agents and tools. Every member is required.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Only {
    /// The accounts: people, and programs that act as one.
    pub accounts: Kind<Accounts>,
    /// The agents.
    pub agents: Kind<Agents>,
    /// The tools.
    pub tools: Kind<Tools>,
}

/// All of a kind, or some of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
#[schemars(rename = "AllOr{T}")]
pub enum Kind<T> {
    /// Every one of the kind.
    All(All),
    /// Those either list names.
    Some(T),
}

/// Some accounts. Both lists are required, and may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Accounts {
    /// These accounts.
    pub identities: Vec<Identity>,
    /// The accounts that carry any one of these tags.
    pub tags: Vec<String>,
}

/// Some agents. Both lists are required, and may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Agents {
    /// These agents.
    pub instances: Vec<exact::Agent>,
    /// The agents that carry any one of these tags.
    pub tags: Vec<String>,
}

/// Some tools. Both lists are required, and may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tools {
    /// These tools.
    pub instances: Vec<Tool>,
    /// The tools that carry any one of these tags.
    pub tags: Vec<String>,
}

/// One tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// Its tool template, by id.
    pub template: String,
    /// The agent whose own it is. Absent for a shared tool, which is no
    /// one agent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<exact::Agent>,
}

impl From<&Tool> for exact::Tool {
    fn from(tool: &Tool) -> exact::Tool {
        exact::Tool { template: tool.template.clone(), owner: tool.owner.clone().map_or(exact::Owner::Template, exact::Owner::Agent) }
    }
}

/// A template's arguments, as an example of them: every account, and no
/// agent or tool.
fn example() -> Value {
    json!({ "targets": { "accounts": "all", "agents": { "instances": [], "tags": [] }, "tools": { "instances": [], "tags": [] } } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(targets: Value) -> Result<Targets, String> {
        serde_json::from_value::<Arguments>(json!({ "targets": targets })).map(|arguments| arguments.targets).map_err(|error| error.to_string())
    }

    fn with(kind: &str, value: Value) -> Value {
        let mut targets = example()["targets"].clone();
        targets[kind] = value;
        targets
    }

    #[test]
    fn the_arguments_are_read() {
        assert_eq!(read(json!("all")), Ok(Targets::All(All::All)));
        assert_eq!(read(example()["targets"].clone()), Ok(Targets::Only(Only { accounts: Kind::All(All::All), agents: Kind::Some(Agents::default()), tools: Kind::Some(Tools::default()) })));
        let whole = json!({
            "accounts": { "identities": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }], "tags": ["oncall"] },
            "agents": { "instances": [{ "template": "9f2c", "index": 2 }], "tags": ["helpers"] },
            "tools": { "instances": [{ "template": "66cc" }, { "template": "77aa", "owner": { "template": "9f2c", "index": 2 } }], "tags": ["desk"] },
        });
        let read = read(whole.clone()).expect("the targets");
        assert_eq!(serde_json::to_value(&read).expect("JSON"), whole);
        // A tool with no owner is a shared one; with one, that agent's own.
        let Targets::Only(Only { tools: Kind::Some(tools), .. }) = read else { panic!("some tools") };
        let agent = exact::Agent { template: "9f2c".to_string(), index: 2 };
        assert_eq!(tools.instances.iter().map(|tool| exact::Tool::from(tool).owner).collect::<Vec<_>>(), [exact::Owner::Template, exact::Owner::Agent(agent)]);
    }

    #[test]
    fn what_is_neither_is_refused() {
        for wrong in [
            json!("any"),
            json!([]),
            json!({}),
            json!({ "accounts": "all" }),
            with("volumes", json!("all")),
            with("accounts", json!("any")),
            with("accounts", json!([])),
            // Both lists are required, and are the kind's own.
            with("accounts", json!({ "identities": [] })),
            with("accounts", json!({ "instances": [], "tags": [] })),
            with("agents", json!({ "tags": [] })),
            with("tools", json!({ "instances": [], "tags": [], "self": true })),
            with("tools", json!({ "instances": [{ "template": "66cc", "owner": "template" }], "tags": [] })),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
        // An agent has no name here.
        for named in [
            with("agents", json!({ "instances": [{ "name": "helper" }], "tags": [] })),
            with("agents", json!({ "instances": [{ "template": "9f2c", "index": 2, "name": "helper" }], "tags": [] })),
            with("tools", json!({ "instances": [{ "template": "77aa", "owner": { "name": "helper" } }], "tags": [] })),
        ] {
            assert!(read(named.clone()).expect_err("refused").contains("never given by name"), "{named}");
        }
        assert!(serde_json::from_value::<Arguments>(json!({ "targets": "all", "other": 1 })).is_err());
    }
}
