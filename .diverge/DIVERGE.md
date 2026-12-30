---
{
  "type": "tool",
  "name": "requests",
  "description": "A tool an agent asks people, other agents and tools with, and gets their answer from, at once or later.",
  "schema": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "Arguments",
    "description": "Whom the agent may ask.",
    "type": "object",
    "properties": {
      "targets": {
        "description": "Whom the agent may ask: the word `\"all\"`, or an object that says\nwhich accounts, which agents and which tools.",
        "$ref": "#/$defs/Targets"
      }
    },
    "additionalProperties": false,
    "required": [
      "targets"
    ],
    "examples": [
      {
        "targets": {
          "accounts": "all",
          "agents": {
            "instances": [],
            "tags": []
          },
          "tools": {
            "instances": [],
            "tags": []
          }
        }
      }
    ],
    "$defs": {
      "Targets": {
        "description": "Everyone, or those an object names.",
        "anyOf": [
          {
            "description": "Every account, agent and tool.",
            "$ref": "#/$defs/All"
          },
          {
            "description": "Those of each kind that its member names.",
            "$ref": "#/$defs/Only"
          }
        ]
      },
      "All": {
        "description": "The word `\"all\"`.",
        "oneOf": [
          {
            "description": "Every one there is.",
            "type": "string",
            "const": "all"
          }
        ]
      },
      "Only": {
        "description": "Some accounts, agents and tools. Every member is required.",
        "type": "object",
        "properties": {
          "accounts": {
            "description": "The accounts: people, and programs that act as one.",
            "$ref": "#/$defs/AllOrAccounts"
          },
          "agents": {
            "description": "The agents.",
            "$ref": "#/$defs/AllOrAgents"
          },
          "tools": {
            "description": "The tools.",
            "$ref": "#/$defs/AllOrTools"
          }
        },
        "additionalProperties": false,
        "required": [
          "accounts",
          "agents",
          "tools"
        ]
      },
      "AllOrAccounts": {
        "description": "All of a kind, or some of it.",
        "anyOf": [
          {
            "description": "Every one of the kind.",
            "$ref": "#/$defs/All"
          },
          {
            "description": "Those either list names.",
            "$ref": "#/$defs/Accounts"
          }
        ]
      },
      "Accounts": {
        "description": "Some accounts. Both lists are required, and may be empty.",
        "type": "object",
        "properties": {
          "identities": {
            "description": "These accounts.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Peer"
            }
          },
          "tags": {
            "description": "The accounts that carry any one of these tags.",
            "type": "array",
            "items": {
              "type": "string"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "identities",
          "tags"
        ]
      },
      "Peer": {
        "description": "The identity the other end's token established: its issuer and its\nsubject, as its [`Authenticator`](super::Authenticator) verified\nthem.\n\nThe one identity of every party: a civilization's account, a provider a\ncivilization is connected to, a civilization a provider serves. On the wire, as\nJSON, `{\"issuer\": …, \"subject\": …}`.",
        "type": "object",
        "properties": {
          "issuer": {
            "description": "The token's `iss`.",
            "type": "string"
          },
          "subject": {
            "description": "The token's `sub`.",
            "type": "string"
          }
        },
        "required": [
          "issuer",
          "subject"
        ]
      },
      "AllOrAgents": {
        "description": "All of a kind, or some of it.",
        "anyOf": [
          {
            "description": "Every one of the kind.",
            "$ref": "#/$defs/All"
          },
          {
            "description": "Those either list names.",
            "$ref": "#/$defs/Agents"
          }
        ]
      },
      "Agents": {
        "description": "Some agents. Both lists are required, and may be empty.",
        "type": "object",
        "properties": {
          "instances": {
            "description": "These agents.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/ExactAgent"
            }
          },
          "tags": {
            "description": "The agents that carry any one of these tags.",
            "type": "array",
            "items": {
              "type": "string"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "instances",
          "tags"
        ]
      },
      "ExactAgent": {
        "description": "One agent, by the template it was made from and its number among\nevery agent the civilization ever made from that template. The pair is\ngiven to nothing else ever, so one that is deleted is named by\nnothing after. No other member decodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The template the agent was made from, by id.",
            "type": "string"
          },
          "index": {
            "description": "The agent's number among all agents the civilization ever made\nfrom that template.",
            "type": "integer",
            "format": "uint64",
            "minimum": 0
          }
        },
        "additionalProperties": false,
        "required": [
          "template",
          "index"
        ]
      },
      "AllOrTools": {
        "description": "All of a kind, or some of it.",
        "anyOf": [
          {
            "description": "Every one of the kind.",
            "$ref": "#/$defs/All"
          },
          {
            "description": "Those either list names.",
            "$ref": "#/$defs/Tools"
          }
        ]
      },
      "Tools": {
        "description": "Some tools. Both lists are required, and may be empty.",
        "type": "object",
        "properties": {
          "instances": {
            "description": "These tools.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Tool"
            }
          },
          "tags": {
            "description": "The tools that carry any one of these tags.",
            "type": "array",
            "items": {
              "type": "string"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "instances",
          "tags"
        ]
      },
      "Tool": {
        "description": "One tool.",
        "type": "object",
        "properties": {
          "template": {
            "description": "Its tool template, by id.",
            "type": "string"
          },
          "owner": {
            "description": "The agent whose own it is. Absent for a shared tool, which is no\none agent's.",
            "anyOf": [
              {
                "$ref": "#/$defs/ExactAgent"
              },
              {
                "type": "null"
              }
            ]
          }
        },
        "additionalProperties": false,
        "required": [
          "template"
        ]
      }
    }
  },
  "memory": 134217728,
  "disk": 1073741824,
  "mode": "lazy",
  "scope": "instance"
}
---
# Requests

Lets an agent ask a question of people, of other agents and of tools,
and get the one answer it gets back, or send them a notice that needs
no answer. A person sees the question or the notice in the Diverge
viewer, or wherever they look at their requests, and answers a
question there.

## Setting it up

Make a tool template, and attach it to each agent that should have it,
or list it in the `tools` of an agent template:

```json
{
  "image": {"digest": "sha256:<this image's digest>",
            "references": [{"registry": "registry.diverge.network", "name": "diverge/requests"}]},
  "extra_memory": 0,
  "extra_disk": 0,
  "arguments": {"targets": {"accounts": "all",
                            "agents": {"instances": [], "tags": []},
                            "tools": {"instances": [], "tags": []}}},
  "authorizer": "admin"
}
```

That lets the agent ask any person, and no agent or tool.

**`targets`** is the one argument, and it is required: whom the agent may
ask. It is `"all"`, for everyone, or an object of all three of these, each
`"all"` or an object of two lists. Both lists are required, and either may
be empty:

| member | its lists |
|---|---|
| `accounts`: people, and programs that act as one | `identities`, each `{"issuer": "…", "subject": "…"}`, and `tags` |
| `agents` | `instances`, each `{"template": "<agent template id>", "index": 1}`, and `tags` |
| `tools` | `instances`, each `{"template": "<tool template id>"}` for a shared tool, with `"owner": {"template": "<agent template id>", "index": 1}` for one agent's own, and `tags` |

- **The agent may ask whoever either list names**: those listed, and those
  that carry any one of the tags.
- **An agent is given by its template and index**, never by its name.
- **Whoever may tag accounts, agents or tools decides with you** whom
  `tags` names.
- **`authorizer`** must allow what `targets` needs: see
  [What it is allowed to do](#what-it-is-allowed-to-do).
- **Each agent has a Requests of its own**, with its own questions and
  answers.

## What an agent does with it

An agent sees each tool as `requests_<name>`.

| tool | what it does |
|---|---|
| `list_targets` | whom it may ask, as the civilization has them now |
| `create_request` | asks a question of some or all of them, and waits for the answer; or sends them a notice |
| `list_requests` | the questions still unanswered, the notices still out, and the answers not yet read |
| `wait_request` | waits again for the answer to a question |
| `read_request` | reads an answer, once |
| `retract_request` | takes back a question or a notice: nobody can answer it or see it after |

- **A question goes to every target**, unless the agent names some of
  them. Naming one that is no target is an error, and nobody is asked.
- **A question gets one answer.** The first to answer has answered it,
  and it is withdrawn from the others.
- **The agent waits 5 minutes for an answer**, unless it says
  otherwise, an hour at most. A wait that runs out ends nothing: the
  question stays open, and the agent can wait again.
- **A notice needs no answer.** Nobody can answer it, and the agent
  does not wait: it stays with whoever it is made of until the agent
  takes it back.
- **An agent has at most 64 questions and notices out at once.**
- **Whether anyone has seen a question is never known.** It waits
  in the requests of everyone it is made of until one of them answers
  it.

## When an answer comes late

An answer that comes while the agent is not waiting is kept, and the
agent is sent a chat message, which starts it if it is not running:

```text
<Requests>
Request 3 has received its response.
</Requests>
```

The agent then reads the answer. Where a question ends with no answer, the
message says so, and why.

## What to know

- **A question survives the tool or the civilization stopping.** It is asked
  again when they are back, under the same number, and whoever it is
  made of sees it again. A notice does too. An agent that was waiting
  for the answer keeps waiting. Whom it may go to is looked at again then,
  so a question to one that is no longer a target ends.
- **Someone who gains a tag has the questions already out to that tag.**
  Someone new to a kind that is `"all"` has only those asked after, unless
  `targets` itself is `"all"`.
- **The tool is kept running while a question or a notice is out.**
- **It has not been run against a live civilization yet.** Its tests play
  the civilization's part.

## What it is allowed to do

What its template's `authorizer` allows. It makes these requests, and gives
a justification with each:

| request | what for |
|---|---|
| `requests/create` | to ask the agent's questions, and send its notices |
| `accounts/list`, `agents/list` and `tools/list`, of those `targets` names, or of a whole kind that is `"all"` | to list whom the agent may ask, and to check that whom it names is one of them |
| `agents/message`, to the agent that has it | the messages above |

`"admin"` allows them, and everything else on your civilization. To allow
it only these, name an authorizer tool of yours that does. With `"none"`
the agent can ask nobody.

- **With `"admin"`, `targets` is the only limit** on whom the agent asks.
  With `"all"` as well, there is none.
- **A kind `targets` names nobody of is never listed.**

## What it keeps

The questions and notices still out, each until it is answered or
taken back, and the answers that nobody was waiting for, each until
the agent reads it, for as long as the agent has the tool.

## If it does not work

| what the agent is told | why | what to do |
|---|---|---|
| "not among this tool's targets" | `targets` does not name whom the agent asked | Make the template with targets that do, or tag them |
| "this tool may ask nobody" | `targets` names nobody there is | Make the template with targets that do |
| "the request would go to nobody" | Whom `targets` or the agent names is not there, or nobody carries the tag | Tag someone, or name someone else |
| "this Requests is not authorized to…" | The template's `authorizer` does not allow that request | Allow it |
| A question is never answered | Nobody it is made of looks at their requests | Open the Diverge viewer as one of those accounts, or have the agent or tool it asks look at its requests |

Source: [github.com/divergenetwork/Requests](https://github.com/divergenetwork/Requests).
