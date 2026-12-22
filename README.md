# Requests

Requests for [Diverge](https://github.com/divergenetwork/Diverge): the
tool an agent asks people, other agents and tools with.

| | |
|---|---|
| **Image** | [`registry.diverge.network/diverge/requests`](https://diverge.network/registry/diverge/requests) |
| **Folder** | [`Requests`](Requests) |
| **Document** | [`Requests/.diverge/DIVERGE.md`](Requests/.diverge/DIVERGE.md) |

`create_request` asks a question, of everyone the tool may ask or of
whom the call names, and waits for the one answer it gets, for five
minutes or as long as the call says, an hour at most. A wait running
out ends nothing: the request stays outgoing, and the agent comes back
for the answer. A request can instead be a notice that takes no
answer, which stays until the agent takes it back. Either outlives the
tool or the daemon stopping: it is asked again when they are back.

| tool | what it does |
|---|---|
| `list_targets` | who can be asked |
| `create_request` | asks a question, and waits for its answer; or sends a notice |
| `list_requests` | the outgoing requests and notices, and the answered ones not yet read |
| `wait_request` | waits again for the answer to an outgoing request |
| `read_request` | reads the response to an answered request, once |
| `retract_request` | takes back an outgoing request or a notice |

Whom the agent may ask is the tool's one argument, `targets`: each a
kind, accounts, agents or tools, and how far into it the agent may
ask. An answer that comes while the agent is not waiting is kept, and
the agent is sent a message, on this daemon or on the agent's own
when it uses the tool from another. The
[document](Requests/.diverge/DIVERGE.md) says how to give an agent the
tool, and the rest.

What follows is for building and releasing the image.

## Building and testing

```sh
cargo test --locked
podman build -f Requests/Containerfile .
```

The tests play the daemon's part with a fake. Those that keep
anything run only with `REQUESTS_TEST_POSTGRES`, the URL of a Postgres
server whose `postgres` database may be used to make others, as
`postgres://user@127.0.0.1:5432`.

Nothing here has been run against a daemon.

## Releasing

By hand: Actions, `release requests`, Run workflow. The image's version
is the `version` of `Requests/Cargo.toml`.

## License

[MIT](LICENSE), © Objective Artificial Intelligence, Inc.
