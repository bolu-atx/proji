//! ID checks for paths and bodies. Plain digits for issue, sprint, board and
//! change IDs. Account IDs go only in JSON, are never empty, have a length
//! limit and no control characters. Keys are never used.

/// The most digits an issue, sprint, board or change ID may have. Jira IDs
/// are small; a longer run of digits is not an ID.
pub const MAX_NUMERIC_ID_LEN: usize = 20;

/// The most chars an account ID may have. The assignable-search spec caps
/// `accountId` at 128 chars; a longer value is not an account ID.
pub const MAX_ACCOUNT_ID_LEN: usize = 128;

/// True for an ID that Jira could have made: digits only, not empty, within
/// the length limit. Never a key, never a path. Used for issue, sprint,
/// board and change IDs.
pub fn is_numeric_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= MAX_NUMERIC_ID_LEN && id.bytes().all(|b| b.is_ascii_digit())
}

/// True for an issue ID. Same rule as [`is_numeric_id`], named for the call
/// sites that read better with it.
pub fn is_issue_id(id: &str) -> bool {
    is_numeric_id(id)
}

/// True for a status-change (transition) ID.
pub fn is_change_id(id: &str) -> bool {
    is_numeric_id(id)
}

/// True for an account ID: not empty, within the length limit, and with no
/// control characters. Account IDs go only in JSON bodies, never in paths.
pub fn is_account_id(id: &str) -> bool {
    if id.is_empty() || id.len() > MAX_ACCOUNT_ID_LEN {
        return false;
    }
    !id.chars().any(|c| c.is_control())
}

/// Checks a list of issue IDs for a move or rank request: not empty, at most
/// [`crate::writes::batches::MAX_BATCH`] (checked by the caller message),
/// every entry digits-only, and no repeats. The first problem wins.
pub fn check_issue_list(ids: &[String], max: usize) -> Result<(), &'static str> {
    if ids.is_empty() {
        return Err("empty");
    }
    if ids.len() > max {
        return Err("too_many");
    }
    for id in ids {
        if !is_issue_id(id) {
            return Err("bad_id");
        }
    }
    let mut seen = std::collections::HashSet::with_capacity(ids.len());
    for id in ids {
        if !seen.insert(id) {
            return Err("repeated");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_only_are_issue_ids() {
        assert!(is_issue_id("10000"));
        assert!(is_issue_id("0"));
        for bad in [
            "", "PR-1", "10001 ", " 10001", "12a", "-1", "+5", "10.5", "0x10",
        ] {
            assert!(!is_issue_id(bad), "{bad:?}");
        }
        assert!(!is_issue_id(&"1".repeat(MAX_NUMERIC_ID_LEN + 1)));
    }

    #[test]
    fn account_ids_reject_empty_long_and_control_chars() {
        assert!(is_account_id("5b10ac8d82e05b22cc7d4ef5"));
        assert!(is_account_id("abc:def"));
        for bad in ["", "a\tb", "a\nb", "a\0b", "a\rb"] {
            assert!(!is_account_id(bad), "{bad:?}");
        }
        assert!(!is_account_id(&"a".repeat(MAX_ACCOUNT_ID_LEN + 1)));
        // "-1" passes the character rules; `apply` refuses it by name, since
        // Jira reads it as "the default assignee". The check lives there so
        // the rule is next to the request it protects.
    }

    #[test]
    fn issue_lists_reject_empty_repeats_and_bad_ids() {
        assert_eq!(check_issue_list(&[], 50), Err("empty"));
        assert_eq!(
            check_issue_list(&["1".to_owned(), "1".to_owned()], 50),
            Err("repeated")
        );
        assert_eq!(
            check_issue_list(&["1".to_owned(), "PR-2".to_owned()], 50),
            Err("bad_id")
        );
        let many: Vec<String> = (0..51).map(|n| n.to_string()).collect();
        assert_eq!(check_issue_list(&many, 50), Err("too_many"));
        assert!(check_issue_list(&["1".to_owned(), "2".to_owned()], 50).is_ok());
    }
}
