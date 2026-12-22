---
{
  "type": "tool",
  "name": "requests",
  "description": "A tool an agent asks people, other agents and tools with, and gets their answer from, at once or later.",
  "schema": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "Arguments",
    "description": "Whom the tool may ask.",
    "type": "object",
    "properties": {
      "targets": {
        "description": "Whom the tool may ask, and so whom it lists: each an object of\none member, named for a kind, `accounts`, `agents` or `tools`,\nwhose value is how far into the kind it reaches, as\n`{\"accounts\": \"any\"}`. A request reaches whoever these reach,\nand nobody else. With none, the tool reaches nobody, and every\nrequest is refused.",
        "type": "array",
        "items": {
          "$ref": "#/$defs/Target"
        }
      }
    },
    "additionalProperties": false,
    "required": [
      "targets"
    ],
    "$defs": {
      "Target": {
        "description": "Some of the accounts, the agents or the tools a daemon has: a kind,\nand how far into it the tool reaches.\n\nIt is an object of one member, named for the kind, holding the\ndaemon's own reach for that kind, as a grant's `within` states it:\n`\"any\"`, the tags object, the kind's own list, and the kind's own\nwords.\n\n```json\n{\"accounts\": \"any\"}\n{\"agents\": {\"any_tags\": [\"oncall\"]}}\n{\"tools\": {\"tools\": [{\"template\": \"9f2c\", \"owner\": \"template\"}]}}\n```\n\nA target is both actions at once: the tool may make a request of\nwhat it reaches, and may list it. Neither is given without the\nother.",
        "oneOf": [
          {
            "description": "Accounts.",
            "type": "object",
            "properties": {
              "accounts": {
                "$ref": "#/$defs/Reach_AccountsListed"
              }
            },
            "required": [
              "accounts"
            ],
            "additionalProperties": false
          },
          {
            "description": "Agents.",
            "type": "object",
            "properties": {
              "agents": {
                "$ref": "#/$defs/AgentsWithin"
              }
            },
            "required": [
              "agents"
            ],
            "additionalProperties": false
          },
          {
            "description": "Tools.",
            "type": "object",
            "properties": {
              "tools": {
                "$ref": "#/$defs/ToolsWithin"
              }
            },
            "required": [
              "tools"
            ],
            "additionalProperties": false
          }
        ]
      },
      "Reach_AccountsListed": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "$ref": "#/$defs/AccountsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "AccountsListed": {
        "description": "Exactly the accounts listed, as a grant's `within` names them: the\nobject `{\"identities\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is an account by its identity, the issuer and the subject the daemon admits it by.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "identities": {
            "description": "The accounts reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Peer"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "identities"
        ]
      },
      "Peer": {
        "description": "The identity the other end's token established: its issuer and its\nsubject, as its [`Authenticator`](super::Authenticator) verified\nthem.\n\nThe one identity of every party: a daemon's account, a provider a\ndaemon is connected to, a daemon a provider serves. On the wire, as\nJSON, `{\"issuer\": …, \"subject\": …}`.",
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
      "Tags": {
        "description": "Which of a kind a grant reaches, by their tags: those carrying\nevery one of `all_tags` and any one of `any_tags`. A member that\nis empty is absent, and passes everything; both empty is every one\nof the kind, which `\"any\"` says more plainly. Read as a TEST, as\nthe daemon reads a `within`: a thing passes when it passes every\nmember given. The two words are the ones every list filter of the\ndaemon's already has, so a grant here and a grant of the daemon's\nread tags the same way. No other member decodes: a `within` that\nnamed something beside its tags would otherwise read as no tags at\nall, which is everything, and a grant must never widen by being\nmisread. Naming records is the other form of a\n[`Reach`](super::Reach), and is never written with this one.",
        "type": "object",
        "properties": {
          "all_tags": {
            "description": "Every one of these among the thing's tags. Absent when empty,\nand then any tags.",
            "type": "array",
            "items": {
              "type": "string"
            }
          },
          "any_tags": {
            "description": "Any one of these among the thing's tags; with `all_tags`, both\nhold. Absent when empty, and then any tags.",
            "type": "array",
            "items": {
              "type": "string"
            }
          }
        },
        "additionalProperties": false
      },
      "AgentsWithin": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "type": "string",
            "const": "attached"
          },
          {
            "type": "string",
            "const": "self"
          },
          {
            "type": "string",
            "const": "never_active"
          },
          {
            "$ref": "#/$defs/AgentsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "AgentsListed": {
        "description": "Exactly the agents listed, as a grant's `within` names them: the\nobject `{\"agents\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a [`Key`]: the template and index that are one agent's on the daemon holding it.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "agents": {
            "description": "The agents reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/Key"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "agents"
        ]
      },
      "Key": {
        "description": "One agent a grant reaches, by what names it once and for all on the\ndaemon that holds it: the template it was made from and its number\namong every agent that daemon ever made from that template. The\npair is given to nothing else ever, so a listed agent that is\ndeleted is reached by nothing after. No name is carried: a name is\noptional and may be given again, and a grant must not come to reach\nanother agent by one being renamed. No other member decodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The template the agent was made from, by id.",
            "type": "string"
          },
          "index": {
            "description": "The agent's number among all agents the daemon ever made from\nthat template.",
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
      "ToolsWithin": {
        "anyOf": [
          {
            "type": "string",
            "const": "any"
          },
          {
            "type": "string",
            "const": "attached"
          },
          {
            "type": "string",
            "const": "self"
          },
          {
            "$ref": "#/$defs/ToolsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "ToolsListed": {
        "description": "Exactly the tools listed, as a grant's `within` names them: the\nobject `{\"tools\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a\n[`Key`]: the tool's template and whose the tool is.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "tools": {
            "description": "The tools reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/ToolKey"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "tools"
        ]
      },
      "ToolKey": {
        "description": "One tool a grant reaches, by what names it once and for\nall on the daemon that holds it: the tool template it is made\nfrom, and whose it is. One JSON object,\n`{\"template\":…,\"owner\":…}`. No other member decodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The tool template, by id.",
            "type": "string"
          },
          "owner": {
            "description": "Whose the tool is: see [`Owner`].",
            "$ref": "#/$defs/ToolKeyOwner"
          }
        },
        "additionalProperties": false,
        "required": [
          "template",
          "owner"
        ]
      },
      "ToolKeyOwner": {
        "description": "Whose a listed tool is: the one agent it is for, or\nnobody in particular. Externally tagged on the wire, snake case:\n`{\"agent\":{\"template\":…,\"index\":…}}`, or the string `\"template\"`. An\nagent is named by its template and index and never by its name,\nwhich may be given again. A tool another daemon runs has no form\nhere: no list names one.",
        "oneOf": [
          {
            "description": "The one agent, once and for all: a tool's whose\ntemplate's image's `scope` is `instance`.",
            "type": "object",
            "properties": {
              "agent": {
                "$ref": "#/$defs/Key"
              }
            },
            "required": [
              "agent"
            ],
            "additionalProperties": false
          },
          {
            "description": "Nobody in particular: a tool's whose template's image's\n`scope` is `template`.",
            "type": "string",
            "const": "template"
          }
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

Say whom the agent may ask, in `targets`, make the tool's template, and
give it to the agent:

```bash
diverge run tools templates create '{
  "image": {"digest": "sha256:<this image's digest>",
            "references": [{"registry": "registry.diverge.network", "name": "diverge/requests"}]},
  "extra_memory": 0,
  "extra_disk": 0,
  "arguments": {"targets": [{"accounts": "any"}]}
}'
# {"created":"<tool template id>"}
diverge run agents edit '{"agent":{"name":"<agent>"},"patch":[{"op":"add","path":"/tools/<tool template id>","value":{}}]}'
```

`targets` is the one argument, and it is required. Each target is a
kind, and how far into it the agent may ask:

| a target | whom it lets the agent ask |
|---|---|
| `{"accounts": "any"}` | every account: people, and programs that act as one |
| `{"accounts": {"identities": [{"issuer": "…", "subject": "…"}]}}` | exactly the accounts listed |
| `{"agents": "any"}` | every agent |
| `{"agents": {"any_tags": ["oncall"]}}` | the agents that carry one of those tags |
| `{"agents": {"agents": [{"template": "…", "index": 0}]}}` | exactly the agents listed |
| `{"tools": "any"}` | every tool |
| `{"tools": {"tools": [{"template": "…", "owner": "template"}]}}` | exactly the tools listed |

- **With no target, `[]`, the agent may ask nobody.**
- **Tags work for all three kinds**, with `all_tags`, `any_tags`, or
  both.
- **Each agent has a Requests of its own**, with its own questions and
  answers.

## What an agent does with it

An agent sees each tool as `requests_<name>`.

| tool | what it does |
|---|---|
| `list_targets` | whom it may ask, as the daemon has them now |
| `create_request` | asks a question of some or all of them, and waits for the answer; or sends them a notice |
| `list_requests` | the questions still unanswered, the notices still out, and the answers not yet read |
| `wait_request` | waits again for the answer to a question |
| `read_request` | reads an answer, once |
| `retract_request` | takes back a question or a notice: nobody can answer it or see it after |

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
agent is sent a chat message, which starts it if it is not running.
An agent that uses the tool from another daemon is sent it there:

```text
<Requests>
Request 3 has received its response.
</Requests>
```

The agent then reads the answer.

## What to know

- **A question survives the tool or the daemon stopping.** It is asked
  again when they are back, under the same number, and whoever it is
  made of sees it again. A notice does too. An agent that was waiting
  for the answer keeps waiting.
- **The tool is kept running while a question or a notice is out.**
- **It has not been run against a live daemon yet.** Its tests play
  the daemon's part.

## What it is allowed to do

- **Ask, and list, whoever `targets` reaches**, and nobody else.
- **Message the agent that uses it**: the message above, on the agent's
  own daemon when it uses the tool from another.

## What it keeps

The questions and notices still out, each until it is answered or
taken back, and the answers that nobody was waiting for, each until
the agent reads it, for as long as the agent has the tool.

## If it does not work

| what the agent is told | why | what to do |
|---|---|---|
| The request is refused: it would go to nobody | `targets` reaches nobody the agent named, or nobody at all | Make the template with targets that reach them |
| A question is never answered | Nobody it is made of looks at their requests | Open the Diverge viewer as one of those accounts, or have the agent or tool it asks look at its requests |
| An open question is gone from the list with no answer | When it was asked again after a stop, `targets` no longer reached anyone it named | Make the template with targets that reach them, and ask again |

Source: [github.com/divergenetwork/Requests](https://github.com/divergenetwork/Requests).
