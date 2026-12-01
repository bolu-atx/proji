//! Whether changes can be made from this engine, for the screens only: a local test server (the first
//! layer of `writes.rs`), or a real site with a permission (story 8.6). It never allows a
//! change: every request is still checked by the layers in `writes.rs`, with the file read again. What
//! is kept here can only refuse one, when the file holds another permission (`real.rs`).

use super::Engine;
use crate::permission::Permission;
use crate::store::name;

/// What the screens say while changes go to a real site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealNote {
    /// For the title bar: `Real changes: APP`.
    pub badge: String,
    /// For each change menu: which site and project it changes.
    pub note: String,
}

impl Engine {
    /// The name of the file of the saved issues.
    pub fn db_name(&self) -> &str {
        &self.db_name
    }

    /// Keeps the permission as it was last read or saved, so that screens need no file for it. True
    /// if it was this one already.
    pub fn remember_permission(&self, permission: Option<Permission>) -> bool {
        let mut state = self.writes();
        let same = state.real == permission;
        state.real = permission;
        same
    }

    /// Reads the permission once, for the screens. Blocking.
    pub(crate) fn refresh_permission(&self) {
        let read = (self.permission_source.0)().ok().flatten();
        self.remember_permission(read);
    }

    /// The words for a real site with a permission, from the one last read. `None` for test data,
    /// with no permission, or with one for another site.
    pub fn real_note(&self) -> Option<RealNote> {
        if name::is_test_name(&self.db_name) {
            return None;
        }
        let permission = self.writes().real.clone()?;
        if !permission.is_well_formed() || name::file_name(&permission.site, None) != self.db_name {
            return None;
        }
        let key = &permission.project.key;
        Some(RealNote {
            badge: format!("Real changes: {key}"),
            note: format!("Changes go to {}, project {key}.", permission.site),
        })
    }

    /// True if the saved issues belong to a local test server, or to a real site with a permission.
    /// A screen uses it to say, before a person types, that changes are not available.
    pub fn changes_here(&self) -> bool {
        name::is_test_name(&self.db_name) || self.real_note().is_some()
    }
}
