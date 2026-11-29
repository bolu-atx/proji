//! Which problems a person should see in the list, and which of them the setup check can help with.

use crate::report::{Problem, ProblemCode};
use crate::views::Attention;

/// True if the settings or the token are missing or wrong. The setup check tells which, and how
/// to fix it. A network or database problem is not one.
pub fn is_setup(code: ProblemCode) -> bool {
    matches!(
        code,
        ProblemCode::ConfigMissing
            | ProblemCode::ConfigInvalid
            | ProblemCode::NoToken
            | ProblemCode::TokenSourceFailed
            | ProblemCode::Unauthorized
            | ProblemCode::Forbidden
            | ProblemCode::ProjectNotFound
            | ProblemCode::StartFieldMissing
            | ProblemCode::StartFieldWrongType
    )
}

/// A problem for the screen.
pub fn of(problem: Problem) -> Attention {
    Attention {
        setup: is_setup(problem.code),
        problem,
    }
}
