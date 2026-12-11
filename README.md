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
for the answer.

| tool | what it does |
|---|---|
| `list_targets` | who can be asked |
| `create_request` | asks a question, and waits for its answer |
| `list_requests` | the outgoing requests, and the answered ones not yet read |
| `wait_request` | waits again for the answer to an outgoing request |
| `read_request` | reads the response to an answered request, once |

Whom the tool may ask is its template's `targets`: each a kind
(accounts, agents, standalone tools, dependency tools) and a reach
into it, which gives the tool both to list what it reaches and to ask
it.

The daemon keeps a request only while whoever made it holds it open,
so the tool holds each one open, and an outgoing request is in its
memory and nowhere else: one that the tool's or the daemon's stop
ended is gone. An answer that comes while no call waits for it is kept
in the instance's database until it is read, once, and the agent that
made the request is sent a message saying its response has come. The
[document](Requests/.diverge/DIVERGE.md) says the rest.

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
