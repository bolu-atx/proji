//! The app's Rust core. `App.tsx` imports these exports from `jira`.

use nsh_core::prelude::*;

pub mod account;
pub mod adf;
pub mod agile;
pub mod agile_view;
pub mod api;
pub mod blockers;
pub mod boards;
pub mod boards_view;
pub mod check;
pub mod config;
pub mod credentials;
pub mod day;
pub mod detail;
pub mod detail_view;
pub mod endpoint;
pub mod fields;
pub mod find;
pub mod finder;
pub mod folders;
pub mod issue;
pub mod library;
pub mod map;
pub mod moves_view;
pub mod onboarding;
pub mod overlay;
pub mod pending;
pub mod permission;
pub mod priorities;
pub mod problem;
pub mod pull_mark;
pub mod pull_requests;
pub mod pull_summary;
pub mod relations;
pub mod remote_search;
pub mod remote_view;
pub mod report;
pub mod search;
pub mod secret;
pub mod settings;
pub mod setup;
pub mod store;
pub mod sync;
pub mod timeline;
pub mod timeline_view;
pub mod token;
pub mod usage;
pub mod views;
pub mod writes;
pub mod writes_view;

pub use onboarding::{Onboarding, OnboardingSession};
pub use setup::Setup;

#[native_module("jira")]
fn native(registry: &mut Registry) {
    registry.module::<Core>();
    registry.module::<Setup>();
    registry.module::<Onboarding>();
    registry.class::<OnboardingSession>();
    registry.module::<views::url::Views>();
    registry.module::<finder::reveal::Find>();
    registry
        .module::<library::Library>()
        .class::<library::Session>()
        .class::<map::RelationMap>();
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
