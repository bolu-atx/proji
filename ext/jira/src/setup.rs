//! The `Setup` module that TSX calls.
//!
//! TSX gets a [`Report`] that is ready to draw. All checks, all text and all
//! network and file work are in Rust. The real keychain is built here, and
//! nowhere else.

use nsh_core::prelude::*;

use crate::api::Timeouts;
use crate::check::{self, Inputs};
use crate::keychain::SystemKeychain;
use crate::report::Report;

/// The setup check: settings, token and the connection to Jira.
#[module]
pub struct Setup;

fn stopped<E>(_: E) -> String {
    "the setup check stopped before it finished".to_owned()
}

#[module]
impl Setup {
    /// Checks the settings file, finds the token, then asks Jira who the
    /// account is and whether each project and the start date field can be
    /// used. Problems are data in the result: it does not reject for them.
    /// Nothing in the result holds the token. It rejects only if the check
    /// itself stops.
    pub async fn check() -> Result<Report, String> {
        let prepared = blocking(|| {
            let home = std::env::home_dir();
            check::prepare(&Inputs {
                env: &|name| std::env::var_os(name),
                home: home.as_deref(),
                keychain: &SystemKeychain,
                limits: Default::default(),
                timeouts: Timeouts::from_env(&|name| std::env::var_os(name)),
            })
        })
        .await
        .map_err(stopped)?;
        match prepared {
            Err(failure) => Ok(failure.into_report()),
            Ok(prepared) => background(check::run(prepared)).await.map_err(stopped),
        }
    }
}
