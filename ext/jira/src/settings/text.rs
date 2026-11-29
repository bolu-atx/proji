//! The fixed texts of Settings. Rust owns all of them.

use crate::onboarding::text::{HELP_URL, TOKEN_URL};
use crate::onboarding::view::Link;

use super::view::SettingsCopy;

/// The page where a person revokes a token.
pub const REVOKE_URL: &str = TOKEN_URL;

/// The fixed texts.
pub fn copy() -> SettingsCopy {
    let s = |text: &str| text.to_owned();
    SettingsCopy {
        title: s("Settings"),
        plain_text_warning: s(
            "proji stores the token as plain text in credentials.json, in a private folder on this Mac that only you can open. Programs that run as you can read it, and backups may include it.",
        ),
        expiry_note: s(
            "A token expires after one year by default. Create it with “Create API token”, not “Create API token with scopes”: proji does not support those yet.",
        ),
        rewrite_note: s(
            "Saving writes config.toml again. Its comments and its layout are not kept. Every setting is kept, and so is token_command.",
        ),
        identity_note: s(
            "The site and the email cannot be changed here. To connect another site or account, disconnect first, then set up again.",
        ),
        token_links: vec![
            Link {
                label: s("Create a token"),
                url: TOKEN_URL.to_owned(),
            },
            Link {
                label: s("Atlassian's help"),
                url: HELP_URL.to_owned(),
            },
        ],
        revoke_note: s(
            "proji cannot revoke a token. It keeps working at Atlassian until you revoke it there.",
        ),
        revoke_link: Link {
            label: s("Revoke a token"),
            url: REVOKE_URL.to_owned(),
        },
        offline_note: s(
            "This view works from the saved settings and the saved issues. It makes no request until you press a check.",
        ),
    }
}
