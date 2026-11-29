//! The app's Rust core. `App.tsx` imports these exports from `jira`.

use nsh_core::prelude::*;

pub mod folders;

#[native_module("jira")]
fn native(registry: &mut Registry) {
    registry.module::<Core>();
}

/// The Rust core.
#[module]
pub struct Core;

#[module]
impl Core {
    /// The version of the Rust core.
    pub fn version() -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_crate_version() {
        assert_eq!(Core::version(), "0.1.0");
    }
}
