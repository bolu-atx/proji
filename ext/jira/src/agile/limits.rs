//! The column limits of the Sprint board (`docs/views.md`, "Show column limits,
//! and warn when one is broken").
//!
//! A limit is broken only by counting the cards that the board's constraint type
//! counts:
//!
//! - `issueCount` counts every card in the column.
//! - `issueCountExclSubs` counts the cards whose issue type level is not `-1`
//!   (`docs/relationships.md`: `-1` is a subtask).
//! - No constraint, or a constraint type that this app does not know, shows the
//!   limit without a verdict: it never claims that a limit is broken.
//!
//! A card whose issue type level is not known may or may not count as a
//! subtask. It gives a definite answer when the count is inside or outside the
//! limit either way. When only the unknown cards decide it, the verdict is
//! [`LimitVerdict::Unknown`] and the words say that the limit may be broken. The
//! caller passes every card of the column, so a filter never changes a verdict.

use crate::boards::{BoardColumn, ConstraintType};
use crate::views::text::issues;

/// The least and the most cards that the board's constraint type counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Counts {
    least: usize,
    most: usize,
}

/// What a column's limits say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitVerdict {
    /// Every limit holds.
    Passed,
    /// A limit is broken by cards that definitely count.
    Broken,
    /// A limit may be broken: the issue type levels of some cards are not known.
    Unknown,
    /// The limits are shown, but the board's constraint type gives no verdict.
    NotChecked,
}

/// One column's limits and the words about them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    /// `Min 2, max 4`, or empty when the column has no limit.
    pub text: String,
    /// What the limits say.
    pub verdict: LimitVerdict,
    /// The warning when a limit is broken or may be: over a max, or under a min.
    /// `None` otherwise.
    pub warning: Option<String>,
}

/// Checks one column. `levels` are the issue type levels of its cards, one for
/// each card, and every card of the column is there.
pub fn check(
    column: &BoardColumn,
    constraint: Option<&ConstraintType>,
    levels: &[Option<i32>],
) -> Limit {
    let text = limit_text(column);
    let Some(constraint) = constraint else {
        return Limit {
            text,
            verdict: LimitVerdict::NotChecked,
            warning: None,
        };
    };
    let counts = match constraint {
        ConstraintType::IssueCount => Counts {
            least: levels.len(),
            most: levels.len(),
        },
        ConstraintType::IssueCountExclSubs => {
            let mut least = 0;
            let mut unknown = 0;
            for level in levels {
                match level {
                    Some(-1) => {}
                    Some(_) => least += 1,
                    None => unknown += 1,
                }
            }
            Counts {
                least,
                most: least + unknown,
            }
        }
        ConstraintType::None | ConstraintType::Other(_) => {
            return Limit {
                text,
                verdict: LimitVerdict::NotChecked,
                warning: None,
            };
        }
    };
    if text.is_empty() {
        return Limit {
            text,
            verdict: LimitVerdict::Passed,
            warning: None,
        };
    }
    let mut verdict = LimitVerdict::Passed;
    let mut warnings = Vec::new();
    let unknown = levels.iter().filter(|level| level.is_none()).count();
    if let Some(max) = column
        .max
        .map(|max| usize::try_from(max).unwrap_or(usize::MAX))
    {
        if counts.least > max {
            verdict = LimitVerdict::Broken;
            warnings.push(format!("{}: over the max of {max}", issues(counts.least)));
        } else if counts.most > max {
            if verdict == LimitVerdict::Passed {
                verdict = LimitVerdict::Unknown;
            }
            warnings.push(format!(
                "May be over the max of {max}: {}",
                level_unknown(unknown)
            ));
        }
    }
    if let Some(min) = column
        .min
        .map(|min| usize::try_from(min).unwrap_or(usize::MAX))
    {
        if counts.most < min {
            verdict = LimitVerdict::Broken;
            warnings.push(format!("{}: under the min of {min}", issues(counts.most)));
        } else if counts.least < min {
            if verdict == LimitVerdict::Passed {
                verdict = LimitVerdict::Unknown;
            }
            warnings.push(format!(
                "May be under the min of {min}: {}",
                level_unknown(unknown)
            ));
        }
    }
    Limit {
        text,
        verdict,
        warning: if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("; "))
        },
    }
}

/// The limit as words: `Min 2, max 4`, or empty when there is no limit.
fn limit_text(column: &BoardColumn) -> String {
    match (column.min, column.max) {
        (None, None) => String::new(),
        (Some(min), None) => format!("Min {min}"),
        (None, Some(max)) => format!("Max {max}"),
        (Some(min), Some(max)) => format!("Min {min}, max {max}"),
    }
}

/// `1 card has no issue type level`, `3 cards have no issue type level`.
fn level_unknown(count: usize) -> String {
    if count == 1 {
        "1 card has no issue type level".to_owned()
    } else {
        format!("{count} cards have no issue type level")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(min: Option<u32>, max: Option<u32>) -> BoardColumn {
        BoardColumn {
            name: "Column".to_owned(),
            status_ids: vec!["1".to_owned()],
            min,
            max,
        }
    }

    fn levels(levels: &[Option<i32>]) -> Vec<Option<i32>> {
        levels.to_vec()
    }

    #[test]
    fn an_issue_count_limit_counts_every_card() {
        let broken = check(
            &column(None, Some(2)),
            Some(&ConstraintType::IssueCount),
            &levels(&[Some(0), Some(-1), Some(0)]),
        );
        assert_eq!(broken.text, "Max 2");
        assert_eq!(broken.verdict, LimitVerdict::Broken);
        assert_eq!(
            broken.warning.as_deref(),
            Some("3 issues: over the max of 2")
        );
        let passed = check(
            &column(Some(2), Some(3)),
            Some(&ConstraintType::IssueCount),
            &levels(&[Some(0), Some(0)]),
        );
        assert_eq!(passed.verdict, LimitVerdict::Passed);
        assert_eq!(passed.warning, None);
        assert_eq!(
            check(
                &column(Some(2), Some(4)),
                Some(&ConstraintType::IssueCount),
                &levels(&[])
            )
            .warning
            .as_deref(),
            Some("0 issues: under the min of 2")
        );
    }

    #[test]
    fn without_subtasks_the_subtask_cards_do_not_count() {
        let passed = check(
            &column(None, Some(2)),
            Some(&ConstraintType::IssueCountExclSubs),
            &levels(&[Some(0), Some(-1), Some(-1)]),
        );
        assert_eq!(passed.verdict, LimitVerdict::Passed);
        assert_eq!(passed.warning, None);
        let broken = check(
            &column(None, Some(1)),
            Some(&ConstraintType::IssueCountExclSubs),
            &levels(&[Some(0), Some(0), Some(-1)]),
        );
        assert_eq!(broken.verdict, LimitVerdict::Broken);
        assert_eq!(
            broken.warning.as_deref(),
            Some("2 issues: over the max of 1")
        );
    }

    #[test]
    fn an_unknown_level_gives_an_unknown_verdict_only_when_it_could_change_it() {
        let cannot = check(
            &column(None, Some(2)),
            Some(&ConstraintType::IssueCountExclSubs),
            &levels(&[Some(0), None]),
        );
        assert_eq!(cannot.verdict, LimitVerdict::Passed);
        assert_eq!(cannot.warning, None);
        let could = check(
            &column(None, Some(1)),
            Some(&ConstraintType::IssueCountExclSubs),
            &levels(&[Some(0), None]),
        );
        assert_eq!(could.verdict, LimitVerdict::Unknown);
        assert_eq!(
            could.warning.as_deref(),
            Some("May be over the max of 1: 1 card has no issue type level")
        );
        let under = check(
            &column(Some(2), None),
            Some(&ConstraintType::IssueCountExclSubs),
            &levels(&[Some(0), None]),
        );
        assert_eq!(under.verdict, LimitVerdict::Unknown);
        assert_eq!(
            under.warning.as_deref(),
            Some("May be under the min of 2: 1 card has no issue type level")
        );
        // Two unknown cards make it a broken min only if both could count, so it
        // is unknown, never definitely broken.
        let two = check(
            &column(Some(3), None),
            Some(&ConstraintType::IssueCountExclSubs),
            &levels(&[Some(0), None, None]),
        );
        assert_eq!(two.verdict, LimitVerdict::Unknown);
        assert!(two.warning.unwrap().contains("May be under the min of 3"));
    }

    #[test]
    fn no_constraint_and_an_unknown_kind_show_the_limit_without_a_verdict() {
        for constraint in [
            None,
            Some(ConstraintType::None),
            Some(ConstraintType::Other("x".to_owned())),
        ] {
            let limit = check(
                &column(Some(2), Some(4)),
                constraint.as_ref(),
                &levels(&[Some(0)]),
            );
            assert_eq!(limit.text, "Min 2, max 4");
            assert_eq!(limit.verdict, LimitVerdict::NotChecked);
            assert_eq!(limit.warning, None);
        }
    }

    #[test]
    fn a_column_without_limits_has_no_words() {
        let limit = check(
            &column(None, None),
            Some(&ConstraintType::IssueCount),
            &levels(&[Some(0)]),
        );
        assert_eq!(limit.text, "");
        assert_eq!(limit.verdict, LimitVerdict::Passed);
        assert_eq!(limit.warning, None);
    }

    #[test]
    fn both_limits_can_be_reported_together() {
        let limit = check(
            &column(Some(3), Some(1)),
            Some(&ConstraintType::IssueCount),
            &levels(&[Some(0), Some(0)]),
        );
        assert_eq!(limit.verdict, LimitVerdict::Broken);
        assert_eq!(
            limit.warning.as_deref(),
            Some("2 issues: over the max of 1; 2 issues: under the min of 3")
        );
    }
}
