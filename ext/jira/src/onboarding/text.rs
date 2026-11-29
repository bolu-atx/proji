//! The fixed texts and the two links of onboarding. Rust owns all of it. TSX only draws it.

use super::view::{Link, OnboardingCopy};

/// Where to create a token.
pub const TOKEN_URL: &str = "https://id.atlassian.com/manage-profile/security/api-tokens";
/// Atlassian's help about tokens.
pub const HELP_URL: &str = "https://support.atlassian.com/atlassian-account/docs/manage-api-tokens-for-your-atlassian-account/";

/// The only two addresses that the screen may open.
pub fn links() -> Vec<Link> {
    vec![
        Link {
            label: "Create a token".to_owned(),
            url: TOKEN_URL.to_owned(),
        },
        Link {
            label: "Atlassian's help".to_owned(),
            url: HELP_URL.to_owned(),
        },
    ]
}

/// The fixed texts.
pub fn copy() -> OnboardingCopy {
    let s = |text: &str| text.to_owned();
    OnboardingCopy {
        welcome_title: s("Welcome to proji"),
        welcome_lead: s(
            "A fast, keyboard-first app for your Jira Cloud issues. Connect your account to begin.",
        ),
        steps_title: s("How to get a token"),
        steps: vec![
            s("Open “Create a token” below and sign in to Atlassian."),
            s(
                "Choose “Create API token”. Do not choose “Create API token with scopes”: proji does not support those yet.",
            ),
            s("Give the token a name, such as proji, and copy it."),
            s(
                "Paste it here. proji keeps it in a private file on this Mac, and never shows it again.",
            ),
        ],
        links: links(),
        expiry_note: s(
            "A token expires after one year by default. When it does, proji will ask you for a new one.",
        ),
        storage_note: s(
            "proji stores the token as plain text in credentials.json, in a private folder on this Mac that only you can open. Programs that run as you can read it, and backups may include it.",
        ),
        site_label: s("Jira site"),
        site_help: s("Your company name, such as your-company, or the full https address."),
        site_placeholder: s("your-company"),
        email_label: s("Email"),
        email_help: s("The email address of your Atlassian account."),
        email_placeholder: s("you@your-company.com"),
        token_label: s("API token"),
        token_help: s("Paste the token you created. It stays hidden."),
        token_held_help: s("A token is entered and stays hidden. Type a new one to replace it."),
        confirm_title: s("Check the address"),
        projects_title: s("Choose your projects"),
        projects_lead: s("proji will keep these projects up to date. You can change them later."),
        filter_label: s("Filter projects"),
        filter_placeholder: s("Type a name or a key"),
        review_title: s("Ready to save"),
        cancel_note: s(
            "Going back keeps what you typed. Closing before you save changes no file, and proji forgets the token.",
        ),
    }
}
