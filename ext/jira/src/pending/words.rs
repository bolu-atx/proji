//! The words on screen: a title, what to do, and a name for screen readers.
//!
//! Every sentence is short and plain, and every one is a `&'static str`, so
//! no sentence can ever carry Jira's reply, comment text, a name, an email
//! or a token. Code that needs data says it with IDs and counts kept next
//! to the words, never inside them.

/// The three sentences for one outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words {
    /// A short title for the screen.
    pub title: &'static str,
    /// What to do next.
    pub what_to_do: &'static str,
    /// The name screen readers announce.
    pub screen_name: &'static str,
}

/// A second change for the same issue and field while one is still open.
pub fn duplicate_change() -> Words {
    Words {
        title: "Already waiting on this",
        what_to_do: "Wait until the open change is finished, then try again.",
        screen_name: "Change already waiting",
    }
}

/// Bad input that can never be sent.
pub fn bad_input() -> Words {
    Words {
        title: "Cannot send this change",
        what_to_do: "Fix the highlighted field, then try again.",
        screen_name: "Change cannot be sent",
    }
}

/// A step taken in the wrong state, such as sending twice.
pub fn wrong_state() -> Words {
    Words {
        title: "Change is past that step",
        what_to_do: "Read the change again and take the step it allows now.",
        screen_name: "Step not allowed now",
    }
}

/// An unclear change blocks a new change for the same field. Only two things
/// are possible: check it with a new read, or close it after the warning.
pub fn unclear_blocks() -> Words {
    Words {
        title: "Not known whether the change was made",
        what_to_do: "Read the issue again to check it. Or close it, and accept that its result stays unknown.",
        screen_name: "Change outcome unclear",
    }
}

/// A person closes an unclear change without a check. The warning comes first.
pub fn close_needs_warning() -> Words {
    Words {
        title: "Close without knowing the result?",
        what_to_do: "The change may or may not have been made. Accept this to close it.",
        screen_name: "Accept warning to close change",
    }
}

/// A new post of a draft whose earlier post is unclear needs the warning.
pub fn post_again_needs_warning() -> Words {
    Words {
        title: "The first post may exist",
        what_to_do: "Posting again can leave the comment twice. Accept this to post it again.",
        screen_name: "Accept warning to post again",
    }
}

/// A change that was closed with its result still not known.
pub fn closed_unknown() -> Words {
    Words {
        title: "Closed, result not known",
        what_to_do: "Jira's value is shown. Start a new change if the issue still needs it.",
        screen_name: "Closed with unknown result",
    }
}

/// A missing or failed read settles nothing.
pub fn read_settles_nothing() -> Words {
    Words {
        title: "Still not known",
        what_to_do: "The read failed or was missing. Read the issue again.",
        screen_name: "Still unclear",
    }
}

/// The old value came back after the wait: the change was not made.
pub fn not_made() -> Words {
    Words {
        title: "Change was not made",
        what_to_do: "Start a new change if the issue still needs it.",
        screen_name: "Change was not made",
    }
}

/// Jira shows another value after the wait: someone may have changed it.
pub fn changed_elsewhere() -> Words {
    Words {
        title: "Issue changed somewhere else",
        what_to_do: "It is not known whether our change was made. Read the issue before trying again.",
        screen_name: "Issue changed somewhere else",
    }
}

/// A comment search that proves nothing. Posting again can make a second
/// comment, so the warning is part of the words.
pub fn comment_cannot_tell() -> Words {
    Words {
        title: "Cannot tell if the comment was posted",
        what_to_do: "Look in Jira first. Posting again can leave the comment twice.",
        screen_name: "Comment outcome unknown",
    }
}

/// A later move group held back because an earlier group is not all done.
pub fn group_held() -> Words {
    Words {
        title: "Later moves not sent",
        what_to_do: "An earlier group is not all done, so its anchor is not certain. Check it first.",
        screen_name: "Later moves not sent",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sentence_is_short_and_plain() {
        for words in [
            duplicate_change(),
            bad_input(),
            wrong_state(),
            unclear_blocks(),
            close_needs_warning(),
            post_again_needs_warning(),
            closed_unknown(),
            read_settles_nothing(),
            not_made(),
            changed_elsewhere(),
            comment_cannot_tell(),
            group_held(),
        ] {
            assert!(!words.title.is_empty() && words.title.len() <= 60);
            assert!(!words.what_to_do.is_empty());
            assert!(!words.screen_name.is_empty());
        }
    }

    #[test]
    fn double_post_warning_is_in_the_words() {
        assert!(comment_cannot_tell().what_to_do.contains("twice"));
    }
}
