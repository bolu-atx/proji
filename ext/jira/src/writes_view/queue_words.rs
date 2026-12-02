//! The ready words of the queue of changes (story 8.10). `say` has them too.

use crate::pending::Words;

/// The change is in the queue.
pub fn queued() -> Words {
    Words {
        title: "Saved. It will be sent soon",
        what_to_do: "You can keep working. Until it is sent, you can cancel it.",
        screen_name: "Saved. It will be sent soon",
    }
}

/// A person cancelled a queued change.
pub fn queue_cancelled() -> Words {
    Words {
        title: "Cancelled",
        what_to_do: "Nothing was sent.",
        screen_name: "Cancelled",
    }
}

/// The change is not queued any more.
pub fn too_late_to_cancel() -> Words {
    Words {
        title: "It is too late to cancel",
        what_to_do: "This change is not waiting any more. Read the changes to see its result.",
        screen_name: "It is too late to cancel",
    }
}

/// The cancel could not be saved.
pub fn cancel_failed() -> Words {
    Words {
        title: "The change could not be cancelled",
        what_to_do: "It may still be sent. Try to cancel it again.",
        screen_name: "The change could not be cancelled",
    }
}

/// A queued change waited too long.
pub fn queue_too_old() -> Words {
    Words {
        title: "It waited too long",
        what_to_do: "It could not be sent within 10 minutes, so nothing was sent. Look at the issue, then try again.",
        screen_name: "It waited too long",
    }
}

/// The clocks cannot prove how long a queued change waited.
pub fn queue_clock() -> Words {
    Words {
        title: "The clock of this Mac changed",
        what_to_do: "proji cannot tell how long this change waited, so nothing was sent. Try again.",
        screen_name: "The clock of this Mac changed",
    }
}

/// The settings, the token or the permission changed after the change was queued.
pub fn queue_changed() -> Words {
    Words {
        title: "The settings or permission changed",
        what_to_do: "This change was made before that, so nothing was sent. Try again.",
        screen_name: "The settings or permission changed",
    }
}

/// The sign-in is paused.
pub fn queue_paused() -> Words {
    Words {
        title: "Sync is paused",
        what_to_do: "Nothing was sent. Fix the sign-in, sync once, then try again.",
        screen_name: "Sync is paused",
    }
}

/// The session closed first.
pub fn queue_closed() -> Words {
    Words {
        title: "proji closed before this was sent",
        what_to_do: "Nothing was sent. Make the change again if you still need it.",
        screen_name: "proji closed before this was sent",
    }
}

/// The details and the lists show different assignees.
pub fn two_assignees() -> Words {
    Words {
        title: "proji shows two assignees for this issue",
        what_to_do: "The details and the lists differ, so nothing was sent. Select the issue and press Cmd+R. If only a board has the issue, refresh the board too. Then try again.",
        screen_name: "proji shows two assignees for this issue",
    }
}

/// proji is ending: the person chose to quit, to close the window or to disconnect.
pub fn closing() -> Words {
    Words {
        title: "proji is closing",
        what_to_do: "Nothing was sent. Make the change again later if you still need it.",
        screen_name: "proji is closing",
    }
}

/// The shown assignee is not the one that the menu opened on.
pub fn assignee_changed() -> Words {
    Words {
        title: "The shown assignee changed",
        what_to_do: "It changed while the menu was open, so nothing was sent. Look at it, then try again.",
        screen_name: "The shown assignee changed",
    }
}

/// The thread of the queue ended with an error.
pub fn queue_broken() -> Words {
    Words {
        title: "proji cannot send changes now",
        what_to_do: "Something went wrong in proji, so nothing was sent. Quit proji, open it again, then try again.",
        screen_name: "proji cannot send changes now",
    }
}

/// The owner of a queued change is gone.
pub fn queue_abandoned() -> Words {
    Words {
        title: "proji stopped before this was sent",
        what_to_do: "Nothing was sent. Make the change again if you still need it.",
        screen_name: "proji stopped before this was sent",
    }
}

/// A claimed change was stopped before its request.
pub fn queue_stopped() -> Words {
    Words {
        title: "It was stopped before it was sent",
        what_to_do: "Nothing was sent. Make the change again if you still need it.",
        screen_name: "It was stopped before it was sent",
    }
}

/// Jira shows another value than the change was based on.
pub fn value_changed() -> Words {
    Words {
        title: "The issue changed in Jira",
        what_to_do: "Someone changed it after you last saw it, so nothing was sent. Look at it, then try again.",
        screen_name: "The issue changed in Jira",
    }
}

/// The saved files cannot be checked.
pub fn settings_unknown() -> Words {
    Words {
        title: "The settings cannot be checked",
        what_to_do: "Nothing was sent. Check the settings, then try again.",
        screen_name: "The settings cannot be checked",
    }
}

/// A queued comment could not check the comments of its issue (story 8.10, step 3). Nothing was
/// sent, and the draft stays. Posting the same draft again asks the question.
pub fn comment_needs_answer() -> Words {
    Words {
        title: "Needs your answer",
        what_to_do: "The comments of this issue could not be read, so proji could not post this comment. Nothing was sent, and the draft stays. Post it again to answer.",
        screen_name: "Comment needs your answer, not posted",
    }
}
