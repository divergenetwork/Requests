---
{
  "type": "tool",
  "name": "requests",
  "description": "A tool an agent asks people, other agents and tools with, and gets their answer from, at once or later.",
  "schema": {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "Arguments",
    "description": "The arguments a tool of this image is made with: whom it may ask.",
    "type": "object",
    "properties": {
      "targets": {
        "description": "Whom the tool may ask, and so whom it lists: each a [`Target`].\nA request reaches whoever these reach, and nobody else. With\nnone, the tool reaches nobody, and every request is refused.",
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
        "description": "Some of the accounts, the agents, the standalone tools or the\ndependency tools a daemon has: a kind, and how far into it the\ntool reaches.\n\nIt is an object of one member, named for the kind, holding the\ndaemon's own reach for that kind, as a grant's `within` states it:\n`\"any\"`, the tags object, the kind's own list, and the kind's own\nwords.\n\n```json\n{\"accounts\": \"any\"}\n{\"agents\": {\"any_tags\": [\"oncall\"]}}\n{\"standalone_tools\": {\"tools\": [{\"template\": \"9f2c\", \"index\": 0}]}}\n```\n\nA target is both actions at once: the tool may make a request of\nwhat it reaches, and may list it. Neither is given without the\nother.",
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
            "description": "Standalone tools.",
            "type": "object",
            "properties": {
              "standalone_tools": {
                "$ref": "#/$defs/StandaloneToolsWithin"
              }
            },
            "required": [
              "standalone_tools"
            ],
            "additionalProperties": false
          },
          {
            "description": "Dependency tools.",
            "type": "object",
            "properties": {
              "dependency_tools": {
                "$ref": "#/$defs/DependencyToolsWithin"
              }
            },
            "required": [
              "dependency_tools"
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
      "StandaloneToolsWithin": {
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
            "$ref": "#/$defs/StandaloneToolsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "StandaloneToolsListed": {
        "description": "Exactly the standalone tools listed, as a grant's `within` names them: the\nobject `{\"tools\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a [`Key`]: the template and index that are one tool's on the daemon holding it.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "tools": {
            "description": "The standalone tools reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/StandaloneToolKey"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "tools"
        ]
      },
      "StandaloneToolKey": {
        "description": "One standalone tool a grant reaches, by what names it once and for\nall on the daemon that holds it: the template it was made from and\nits number among every tool that daemon ever made from that\ntemplate. The pair is given to nothing else ever, so a listed tool\nthat is deleted is reached by nothing after. No name is carried: a\nname is optional and may be given again, and a grant must not come\nto reach another tool by one being renamed. No other member\ndecodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The template the tool was made from, by id.",
            "type": "string"
          },
          "index": {
            "description": "The tool's number among all tools the daemon ever made from\nthat template.",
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
      "DependencyToolsWithin": {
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
            "$ref": "#/$defs/DependencyToolsListed"
          },
          {
            "$ref": "#/$defs/Tags"
          }
        ]
      },
      "DependencyToolsListed": {
        "description": "Exactly the dependency tools listed, as a grant's `within` names them: the\nobject `{\"tools\":[…]}`, one member and no other, so that it\ndecodes as neither the word `\"any\"` nor a tags test. Each is a [`Key`]: the dependency template and whose the tool is.\nIt reaches those and no other, whatever their tags, judged at every\nrequest; one that does not exist, or no longer does, is reached by\nnothing. An empty list reaches nothing. See\n[`Reach`](crate::shared::permission::Reach).",
        "type": "object",
        "properties": {
          "tools": {
            "description": "The dependency tools reached.",
            "type": "array",
            "items": {
              "$ref": "#/$defs/DependencyToolKey"
            }
          }
        },
        "additionalProperties": false,
        "required": [
          "tools"
        ]
      },
      "DependencyToolKey": {
        "description": "One dependency tool a grant reaches, by what names it once and for\nall on the daemon that holds it: the dependency template it runs\nfrom, and whose it is. One JSON object,\n`{\"template\":…,\"owner\":…}`. No other member decodes.",
        "type": "object",
        "properties": {
          "template": {
            "description": "The dependency template, by id.",
            "type": "string"
          },
          "owner": {
            "description": "Whose the tool is: see [`Owner`].",
            "$ref": "#/$defs/DependencyToolKeyOwner"
          }
        },
        "additionalProperties": false,
        "required": [
          "template",
          "owner"
        ]
      },
      "DependencyToolKeyOwner": {
        "description": "Whose a listed dependency tool is: the one agent it is for, or\nnobody in particular. Externally tagged on the wire, snake case:\n`{\"agent\":{\"template\":…,\"index\":…}}`, or the string `\"template\"`. An\nagent is named by its template and index and never by its name,\nwhich may be given again.",
        "oneOf": [
          {
            "description": "The one agent, once and for all: a tool's whose\ntemplate's `scope` is `instance`.",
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
            "description": "Every agent that declares the template: a tool's whose\ntemplate's `scope` is `template`.",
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

The tool an agent asks people, other agents and tools with. Source:
[github.com/divergenetwork/Requests](https://github.com/divergenetwork/Requests).

An agent asks a question with `create_request`, and the call waits for
the one answer the question gets. Where the answer does not come in
that time, the request stays **outgoing**: the tool keeps it open, and
the agent comes back for the answer with `wait_request`, or finds it
with `list_requests` and reads it with `read_request`. Where the
answer comes while the agent is not waiting, the tool
[sends the agent a message](#the-message).

A request is the daemon's own: what `diverge run requests create`
makes, and what `diverge run requests listen` is sent and answers.

Each agent has a Requests of its own. The image's `scope` is
`instance`: declared by an agent's image, it is that agent's alone,
and so are its requests.

## Arguments

```json
{
  "targets": [
    { "accounts": "any" },
    { "agents": { "any_tags": ["oncall"] } },
    { "standalone_tools": { "tools": [{ "template": "9f2c", "index": 0 }] } }
  ]
}
```

- **`targets` says whom the tool may ask.** It is required, and may be
  empty: a tool with no target may ask nobody.
- **A target is one kind and a reach into it.** The kind is
  `accounts`, `agents`, `standalone_tools` or `dependency_tools`. The
  reach is what a grant's `within` is for that kind: `"any"`; tags, as
  `{"all_tags": […], "any_tags": […]}`; the kind's own list, as
  `{"identities": […]}`, `{"agents": […]}` or `{"tools": […]}`; and
  for agents and tools the kind's own words, such as `"attached"`.
- **A target gives both actions, and never one of them.** The tool may
  make a request of what the target reaches, and may list it. Each
  target is one grant the tool declares, with the actions `request`
  and `list`.
- It takes no credential.

## Tools

| tool | what it does |
|---|---|
| `list_targets` | who can be asked |
| `create_request` | asks a question, and waits for its answer |
| `list_requests` | the outgoing requests, and the answered ones not yet read |
| `wait_request` | waits again for the answer to an outgoing request |
| `read_request` | reads the response to an answered request, once |

### `list_targets`

It takes nothing, and answers who the targets reach, as the daemon has
them now:

```json
{
  "accounts": [{ "identity": { "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }, "connected": true, "tags": ["oncall"] }],
  "agents": [{ "name": "helper", "template": "9f2c", "index": 3, "tags": [] }],
  "standalone_tools": [],
  "dependency_tools": [{ "template": "77aa", "owner": "template", "tags": [] }]
}
```

- **Each is stated as a request names it**: an account by its
  `identity`; an agent or a standalone tool by `{"name": …}`, or by
  its `template` and `index`; a dependency tool by its `template` and
  `owner`.
- **At most 500 of a kind are answered.** `more_of` names the kinds
  that have more.
- **Whether one of them is listening is not known.** A request waits
  for a party that is not, and `delivered_to` says who was sent it.

### `create_request`

```json
{ "request": "Deploy to production?" }
```

```json
{ "request": "Ready?", "to": { "accounts": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.alice" }], "agent_tags": ["oncall"] }, "wait_seconds": 60 }
```

- **`request` is the question**, as text.
- **`to` says whom it is made of**, and may be left out: the request
  is then made of every target. Its members are the daemon's:
  `accounts`, `account_tags`, `agents`, `agent_tags`,
  `standalone_tools`, `standalone_tool_tags`, `dependency_tools` and
  `dependency_tool_tags`.
- **What is named and is no target is passed over**, without an
  error. A request that would go to nobody is refused.
- **One answer.** The first party to answer has answered the request,
  and the daemon withdraws it from the others.
- **`wait_seconds`** is how long the call waits: 300 where absent,
  from 0 to 3600.
- **Answered in that time**, the call answers the response, and the
  request is gone:

  ```json
  {"index":0,"state":"answered","request":"Deploy to production?","asked":"2026-12-10T09:00:00Z","from":{"type":"client","identity":{"issuer":"https://identity.diverge.network","subject":"ronald.alice"}},"answered":"2026-12-10T09:00:41Z"}
  ```

  That is the first block of the call's content, as text. The blocks
  after it are the response's own content, as it was written.
- **Not answered in that time**, the call answers the request's index,
  and who has been sent it so far:

  ```json
  { "index": 0, "state": "outgoing", "delivered_to": [{ "type": "client", "identity": { "issuer": "https://identity.diverge.network", "subject": "ronald.alice" } }] }
  ```

- **A wait running out ends nothing.** The request stays outgoing
  until it is answered.
- **At most 64 requests are outgoing at once.**

### `list_requests`

It takes nothing, and answers `requests`, by index:

```json
{ "requests": [
  { "index": 0, "request": "Deploy to production?", "asked": "2026-12-10T09:00:00Z", "state": "answered", "from": { "type": "client", "identity": { "issuer": "https://identity.diverge.network", "subject": "ronald.alice" } }, "answered": "2026-12-10T09:07:12Z" },
  { "index": 1, "request": "Ready?", "asked": "2026-12-10T09:05:00Z", "state": "outgoing", "delivered_to": [] }
] }
```

- **`outgoing`**: nobody has answered. `wait_request` waits for it.
- **`answered`**: it was answered while no call waited for it, and has
  not been read. `read_request` reads it. The agent that made it was
  sent [the message](#the-message) when the answer came.
- **Nothing else is listed**: not a request whose response a call was
  given, and not one that ended with no answer.

### `wait_request`

```json
{ "index": 1, "wait_seconds": 600 }
```

It waits for the answer to request `index`, and answers as
`create_request` does: the response, where it has come or comes in
`wait_seconds`, and the request is then gone; or `state` `outgoing`.
`wait_seconds` is 300 where absent, from 0 to 3600.

### `read_request`

```json
{ "index": 0 }
```

It answers the response to request `index`, as `create_request` does,
and the request is then gone. A request that is outgoing has no
response to read, and is an error.

## What becomes of a request

- **A response is given once.** The call that is given it, whichever
  of the three it is, is the last to see it: the request is listed no
  longer, and its index names nothing. Calls that wait for one request
  at the same moment are each given its response.
- **An answer no call waits for is announced**, to the agent that
  made the request: see [the message](#the-message).
- **An index is never used twice.** Indices count up from 0, and go on
  from where they were when the tool starts again.
- **An index that names nothing is an error**, which says what that
  may mean: no request was made with it, its response was read, or it
  ended before it was answered.
- **An outgoing request is kept nowhere.** The daemon keeps a request
  only while the tool that made it holds it open. Where the tool's
  container or the daemon stops, every outgoing request is gone:
  nobody can answer it, and it is listed no longer. A call that waits
  for a request when it ends is told why.
- **No tool takes a request back.**
- **The requests are the tool's, and not a caller's.** A standalone
  tool of this image that is attached to several agents has one list,
  which they share.

## The message

An answer that comes while a call waits for its request is given to
that call, and nothing more happens. An answer that comes while no
call waits is kept, and the agent that made the request is sent this,
as a chat message, with the request's index in it:

```text
<Requests>
Request 3 has received its response.
</Requests>
```

- **It goes to the agent that made the request**: the one whose call
  to `create_request` it was, as the daemon attests the caller, and
  never as the call says.
- **It is sent once the answer can be read**, so `read_request` with
  that index answers the response.
- **An agent that is not running is started by it**, as by any
  message.
- **A request no agent made has no message.** A person's call, through
  the daemon, is such a one: its answer is listed, and nobody is told.
- **A message that cannot be sent is not sent again.** The answer is
  kept and listed all the same.
- **An answer a call was given is not announced.**

## What it keeps

- **The answers nobody waited for, in the instance's database**, each
  until it is read. An answer given to a call that waited for it is
  never written.
- **Where the indices have got to**, in the same database.
- **Nothing else.** The outgoing requests are in the program's memory.

The tool is `lazy`: it runs while something is asked of it, and while
a request of its is outgoing, since an open request holds its
container up. With none outgoing it is stopped, and the answers not
yet read wait in the database for the next call.

An answer that comes while no call waits is written as the request
closes, in the seconds before the daemon stops an idle container.
Where the database cannot be written then, that answer is lost with
the container.

## What it needs

128 MiB of memory and 1 GiB of disk, and no network.

Of the daemon, one grant to send a message to the agents it is
attached to, one for each target, and no other:

```json
{ "agents": { "actions": ["message"], "within": "attached" } }
{ "accounts": { "actions": ["request", "list"], "within": "any" } }
```

## Not verified

The tool's tests play the daemon's part with a fake. Nothing here has
been run against a daemon: that a request is made, delivered and
answered through one, that the `list` action reaches exactly what the
`request` action does, and that the message reaches the agent, are
read from the SDK and not observed.
