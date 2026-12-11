//! The arguments a tool of this image is made with: the `arguments` of
//! its template.

use diverge_sdk::shared::permission::{Grant, Reach, accounts, agents, dependency_tools, standalone_tools};
use serde::{Deserialize, Serialize};

// Every member is stated here and nowhere else: `--schema` prints this
// type's JSON Schema, which is the `schema` of the image's
// `.diverge/DIVERGE.md`, and `/register` reads the arguments as this
// type. An unknown member is refused, so a misspelled setting is never
// silently ignored.

/// The arguments a tool of this image is made with: whom it may ask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Arguments {
    /// Whom the tool may ask, and so whom it lists: each a [`Target`].
    /// A request reaches whoever these reach, and nobody else. With
    /// none, the tool reaches nobody, and every request is refused.
    pub targets: Vec<Target>,
}

/// Some of the accounts, the agents, the standalone tools or the
/// dependency tools a daemon has: a kind, and how far into it the
/// tool reaches.
///
/// It is an object of one member, named for the kind, holding the
/// daemon's own reach for that kind, as a grant's `within` states it:
/// `"any"`, the tags object, the kind's own list, and the kind's own
/// words.
///
/// ```json
/// {"accounts": "any"}
/// {"agents": {"any_tags": ["oncall"]}}
/// {"standalone_tools": {"tools": [{"template": "9f2c", "index": 0}]}}
/// ```
///
/// A target is both actions at once: the tool may make a request of
/// what it reaches, and may list it. Neither is given without the
/// other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Target {
    /// Accounts.
    Accounts(Reach<accounts::Listed>),
    /// Agents.
    Agents(agents::Within),
    /// Standalone tools.
    StandaloneTools(standalone_tools::Within),
    /// Dependency tools.
    DependencyTools(dependency_tools::Within),
}

impl From<Target> for Grant {
    /// The daemon's grant a [`Target`] is: the same kind and reach,
    /// and its `request` and `list` actions.
    fn from(target: Target) -> Grant {
        match target {
            Target::Accounts(within) => Grant::Accounts(accounts::Permission::Over { actions: vec![accounts::Over::Request, accounts::Over::List], within }),
            Target::Agents(within) => Grant::Agents(agents::Permission::Over { actions: vec![agents::Over::Request, agents::Over::List], within }),
            Target::StandaloneTools(within) => Grant::StandaloneTools(standalone_tools::Permission::Over { actions: vec![standalone_tools::Over::Request, standalone_tools::Over::List], within }),
            Target::DependencyTools(within) => Grant::DependencyTools(dependency_tools::Permission::Over { actions: vec![dependency_tools::Over::Request, dependency_tools::Over::List], within }),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_arguments_are_read() {
        let arguments: Arguments = serde_json::from_value(json!({ "targets": [
            { "accounts": "any" },
            { "accounts": { "identities": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }] } },
            { "agents": { "any_tags": ["oncall"] } },
            { "agents": "attached" },
            { "standalone_tools": { "tools": [{ "template": "abc", "index": 0 }] } },
            { "dependency_tools": { "all_tags": ["desk"] } },
        ] }))
        .expect("the arguments");
        assert_eq!(arguments.targets.len(), 6);
        assert_eq!(serde_json::from_value::<Arguments>(json!({ "targets": [] })).expect("no target").targets, Vec::new());
        // The list is required, a kind is one of the four, and a target carries no actions of its own.
        for wrong in [json!({}), json!({ "targets": [{ "volumes": "any" }] }), json!({ "targets": [{ "accounts": { "actions": ["request"], "within": "any" } }] }), json!({ "targets": [], "other": 1 })] {
            assert!(serde_json::from_value::<Arguments>(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_target_is_one_grant_to_ask_and_to_list() {
        let targets: Vec<Target> = serde_json::from_value(json!([{ "accounts": "any" }, { "agents": { "any_tags": ["oncall"] } }, { "standalone_tools": "attached" }, { "dependency_tools": "self" }])).expect("the targets");
        let grants: Vec<Grant> = targets.into_iter().map(Grant::from).collect();
        assert_eq!(
            serde_json::to_value(grants).expect("the grants are JSON"),
            json!([
                { "accounts": { "actions": ["request", "list"], "within": "any" } },
                { "agents": { "actions": ["request", "list"], "within": { "any_tags": ["oncall"] } } },
                { "standalone_tools": { "actions": ["request", "list"], "within": "attached" } },
                { "dependency_tools": { "actions": ["request", "list"], "within": "self" } },
            ])
        );
    }
}
