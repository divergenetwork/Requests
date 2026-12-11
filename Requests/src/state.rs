//! What every door of the program shares.

use std::sync::Arc;

/// The container's own.
#[derive(Default)]
pub struct State {}

/// The state, shared.
pub type Shared = Arc<State>;
