//! The words of moves and ranks (story 8.4): refusals before anything is sent, and the result of
//! one issue. Every sentence is a `&'static str`, so none can carry Jira's reply, a name, an email
//! or a token. Counts and IDs travel next to the words, never inside them.

use super::PendingState;
use super::words::{self, Words};

/// The board is not as the person saw it.
pub fn board_changed() -> Words {
    Words {
        title: "The board has changed",
        what_to_do: "An issue is not where you saw it. Refresh the board and choose again. Nothing was sent.",
        screen_name: "Board has changed, nothing sent",
    }
}

/// Planning is grouped by person, so its rows are not in Jira's order.
pub fn grouped() -> Words {
    Words {
        title: "Reordering is off",
        what_to_do: "The issues are grouped by person, not in Jira's order. Turn off Group by person in the Display menu. Nothing was sent.",
        screen_name: "Reordering is off while grouped, nothing sent",
    }
}

/// The target sprint is closed, gone, or not shown by this board.
pub fn sprint_not_open() -> Words {
    Words {
        title: "The sprint cannot take issues",
        what_to_do: "It is closed, gone, or this board does not show it. Refresh the board and choose again. Nothing was sent.",
        screen_name: "Sprint cannot take issues, nothing sent",
    }
}

/// The issue to rank next to is not in the list.
pub fn anchor_missing() -> Words {
    Words {
        title: "The issue to rank next to is not there",
        what_to_do: "It left that place. Refresh the board and choose again. Nothing was sent.",
        screen_name: "Anchor issue missing, nothing sent",
    }
}

/// A board, a list or the account could not be read in full.
pub fn not_read() -> Words {
    Words {
        title: "The board could not be read in full",
        what_to_do: "proji cannot be sure where the issues are, so it sent nothing. Check the connection, refresh the board and try again.",
        screen_name: "Board could not be read, nothing sent",
    }
}

/// The board does not exist or cannot be seen.
pub fn board_missing() -> Words {
    Words {
        title: "The board is not available",
        what_to_do: "It is gone, or this account cannot see it. Refresh the boards. Nothing was sent.",
        screen_name: "Board not available, nothing sent",
    }
}

/// A saved move could not be read. Its issues are not known, so no move can be sent.
pub fn unreadable_move() -> Words {
    Words {
        title: "A saved move cannot be read",
        what_to_do: "A saved move is damaged, and it may be for any issue. proji cannot tell where those issues are. Nothing was sent. Restart proji and try again.",
        screen_name: "Saved move unreadable, nothing sent",
    }
}

/// The account of the token is not the account of the saved issues.
pub fn account_changed() -> Words {
    Words {
        title: "The account has changed",
        what_to_do: "The token belongs to another account than the saved issues. Nothing was sent.",
        screen_name: "Account changed, nothing sent",
    }
}

/// A move of these issues is still open: wait for the next sync.
pub fn wait_for_sync() -> Words {
    Words {
        title: "Wait for the next sync",
        what_to_do: "A move of these issues is still open. Wait for the next sync, then try again. Nothing was sent.",
        screen_name: "Wait for the next sync, nothing sent",
    }
}

/// A move of these issues has an unclear result: check or close that change first.
///
/// Used when what keeps the order unknown is an `Unclear` (or `Partial`) part, not a move that
/// waits for a sync: a sync never ends an unclear part, so telling the person to wait would be
/// wrong. A check or a close does end it (`check_change`, `close_unclear_change`).
pub fn move_unclear() -> Words {
    Words {
        title: "A move here has an unclear result",
        what_to_do: "One of these issues has an open move whose result is not known. Check or close that change from the issue's changes or from the open changes, then try again. Nothing was sent.",
        screen_name: "Unclear move, nothing sent",
    }
}

/// A move or rank that asks for nothing or cannot be sent.
pub fn bad_move() -> Words {
    Words {
        title: "Cannot send this move",
        what_to_do: "Choose the issues, the place they go to and where to put them, then try again. Nothing was sent.",
        screen_name: "Move cannot be sent",
    }
}

/// The issues are in the place they go to, in the order that was asked for already.
pub fn nothing_to_move() -> Words {
    Words {
        title: "Nothing to change",
        what_to_do: "The issues are in this order already. Nothing was sent.",
        screen_name: "Nothing to change, nothing sent",
    }
}

/// No allowed status change leads into the column.
pub fn no_column_change() -> Words {
    Words {
        title: "No status change leads to this column",
        what_to_do: "Jira allows no change of this issue into this column. Open the issue in Jira.",
        screen_name: "No status change leads to this column",
    }
}

/// A move's place is proven but its order was not.
pub fn order_not_proved() -> Words {
    Words {
        title: "Moved. The order was not checked",
        what_to_do: "The issue is in its new place. proji could not prove that it is next to the issue you chose.",
        screen_name: "Moved, order not checked",
    }
}

/// The words for one issue of a move, from its state.
pub fn issue_words(state: PendingState) -> Words {
    match state {
        PendingState::Done => Words {
            title: "Moved",
            what_to_do: "The issue is where you sent it.",
            screen_name: "Issue moved",
        },
        PendingState::Rejected => Words {
            title: "Jira said no",
            what_to_do: "Jira clearly said no before changing anything. The issue is back in its old place.",
            screen_name: "Issue rejected, back in its old place",
        },
        PendingState::NotSent => Words {
            title: "Not sent",
            what_to_do: "Nothing was sent for this issue. It is back in its old place.",
            screen_name: "Issue not sent, back in its old place",
        },
        PendingState::NotMade => words::not_made(),
        PendingState::ClosedUnknown => words::closed_unknown(),
        PendingState::Queued | PendingState::Saved | PendingState::Sending => Words {
            title: "Waiting for Jira",
            what_to_do: "The move is saved and not finished.",
            screen_name: "Issue move waiting",
        },
        PendingState::Unclear | PendingState::Partial => Words {
            title: "Not known whether it moved",
            what_to_do: "The request may have reached Jira. Check the board. proji will not send it again.",
            screen_name: "Not known whether the issue moved",
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sentence_is_short_plain_and_says_what_was_sent() {
        for words in [
            board_changed(),
            sprint_not_open(),
            anchor_missing(),
            not_read(),
            board_missing(),
            account_changed(),
            bad_move(),
            order_not_proved(),
            nothing_to_move(),
            no_column_change(),
            unreadable_move(),
            move_unclear(),
            wait_for_sync(),
        ] {
            assert!(
                !words.title.is_empty() && words.title.len() <= 60,
                "{words:?}"
            );
            assert!(!words.what_to_do.is_empty() && !words.screen_name.is_empty());
        }
        // A refusal before sending says that nothing was sent.
        for words in [
            board_changed(),
            sprint_not_open(),
            anchor_missing(),
            board_missing(),
            account_changed(),
            bad_move(),
            nothing_to_move(),
            unreadable_move(),
            move_unclear(),
        ] {
            assert!(words.what_to_do.contains("Nothing was sent"), "{words:?}");
        }
        // The two waiting words name different ways out: a check or a close, or a sync.
        assert!(move_unclear().what_to_do.contains("Check or close"));
        assert!(!move_unclear().what_to_do.contains("next sync"));
        assert!(wait_for_sync().what_to_do.contains("next sync"));
        assert!(not_read().what_to_do.contains("sent nothing"));
    }

    #[test]
    fn an_unclear_issue_never_says_it_moved_or_that_nothing_was_sent() {
        let words = issue_words(PendingState::Unclear);
        assert!(words.title.contains("Not known"));
        assert!(!words.what_to_do.contains("Nothing was sent"));
        assert!(
            issue_words(PendingState::NotSent)
                .what_to_do
                .contains("Nothing was sent")
        );
    }
}
