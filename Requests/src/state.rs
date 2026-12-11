//! What every door of the program shares.

use std::sync::Arc;

use diverge_sdk::container_proxy::inside::Client;

use crate::ask::Ask;
use crate::requests::Requests;
use crate::store::Store;

/// The container's own: its client of the proxy beside it, the daemon
/// it asks, its database, and the requests it has made.
#[derive(Default)]
pub struct State {
    /// The proxy, as one client: the daemon and Postgres.
    pub client: Client,
    /// What a request is asked of: the daemon, over a connection kept.
    pub ask: Ask,
    /// The answers nobody waited for, and the indices.
    pub store: Store,
    /// The requests in memory: the outgoing ones.
    pub requests: Requests,
}

/// The state, shared.
pub type Shared = Arc<State>;

/// A tool whose daemon is a fake and whose database is a new one, for
/// a test: the tool, the fake, and where the database is. Nothing
/// without `REQUESTS_TEST_POSTGRES`: see [`fresh`](crate::store::fresh).
#[cfg(test)]
pub async fn faked(what: &str) -> Option<(Shared, Arc<crate::ask::fake::Fake>, String)> {
    let url = crate::store::fresh(what).await?;
    let fake = Arc::new(crate::ask::fake::Fake::default());
    Some((Arc::new(State { ask: Ask::of(fake.clone()), store: Store::at(url.clone()), ..State::default() }), fake, url))
}
