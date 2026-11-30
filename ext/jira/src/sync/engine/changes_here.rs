//! Whether this engine belongs to a local test server (the first layer of `writes.rs`), for the screens only.
//! It decides NOTHING about sending: every request is still checked by the layers in `writes.rs`.
//! Written, not run.

use super::Engine;
use crate::store::name;

impl Engine {
    /// True if the saved issues belong to a local test server (the same name check as the first layer
    /// of every change). A screen uses it to say, before a person types, that changes are not available.
    pub fn changes_here(&self) -> bool {
        name::is_test_name(&self.db_name)
    }
}
