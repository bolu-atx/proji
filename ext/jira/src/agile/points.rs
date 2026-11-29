//! Points (`docs/views.md`, "Use the board's points field... Show missing
//! estimates as 'no estimate', not zero").
//!
//! - The unit comes from the board's estimation: a field with its name, issue
//!   counts, or none. An estimation type that this app does not know shows no
//!   points and says so: it never guesses a unit.
//! - An issue whose estimate is `null` has **no estimate**. An issue whose
//!   estimate is absent or unreadable has an **estimate that is not known**. Zero
//!   is 0. Missing never reads as zero, and no issue is dropped silently.
//! - Every issue of a set counts, subtasks included: neither the board's
//!   estimation nor `docs/views.md` excludes any issue from points.
//! - Amounts are added in millionths, so `0.1 + 0.2` shows `0.3`, never
//!   `0.30000000000000004`, and a whole number shows no fraction.
//! - A set part of another set, such as the matching issues of a filter or the
//!   done issues of a sprint, shows `8 of 12`. The notes and the counts of
//!   missing estimates describe the whole set, so a part never hides what the
//!   whole is missing.

use crate::boards::issues::Estimate;
use crate::boards::{Estimation, EstimationType};

/// What an issue with a `null` estimate says.
pub const NO_ESTIMATE: &str = "No estimate";

/// What an issue whose estimate cannot be read says.
pub const UNKNOWN_ESTIMATE: &str = "Estimate not known";

/// Millionths: amounts are added as whole numbers.
const SCALE: i128 = 1_000_000;

/// The unit of one board's points.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PointsUnit {
    /// The board's estimate field, with the name Jira gives it. An empty name
    /// says "points".
    Field(String),
    /// The number of issues: each issue counts 1.
    Issues,
    /// The board has no estimates.
    None,
    /// The board's estimation type is one that this app does not know. It shows
    /// no points instead of guessing a unit.
    Unsupported,
}

impl PointsUnit {
    /// The unit of one board, from its estimation.
    pub fn of(estimation: &Estimation) -> PointsUnit {
        match &estimation.kind {
            EstimationType::Field => {
                PointsUnit::Field(estimation.field_name.clone().unwrap_or_default())
            }
            EstimationType::IssueCount => PointsUnit::Issues,
            EstimationType::None => PointsUnit::None,
            EstimationType::Other(_) => PointsUnit::Unsupported,
        }
    }

    /// The unit's name: the field's name, `points` when Jira named none, or
    /// `issues`. Empty when the board shows no points.
    pub fn label(&self) -> String {
        match self {
            PointsUnit::Field(name) if !name.trim().is_empty() => name.trim().to_owned(),
            PointsUnit::Field(_) => "points".to_owned(),
            PointsUnit::Issues => "issues".to_owned(),
            PointsUnit::None | PointsUnit::Unsupported => String::new(),
        }
    }

    /// One issue's points for a card or a row: `3`, `2.5`, `No estimate` or
    /// `Estimate not known`. `None` when the board shows no amount per issue,
    /// which is the case for issue counts and for no estimates.
    pub fn card_text(&self, estimate: Estimate) -> Option<String> {
        match self {
            PointsUnit::Field(_) => Some(match estimate {
                Estimate::Value(value) if value.is_finite() => decimal_text(micro(value)),
                Estimate::Value(_) | Estimate::Absent | Estimate::Invalid => {
                    UNKNOWN_ESTIMATE.to_owned()
                }
                Estimate::Null => NO_ESTIMATE.to_owned(),
            }),
            PointsUnit::Issues | PointsUnit::None | PointsUnit::Unsupported => None,
        }
    }

    /// One issue's points for an accessible name, with the unit: `3 Story
    /// Points`, `No estimate` or `Estimate not known`. `None` when the board
    /// shows no amount per issue.
    pub fn access_text(&self, estimate: Estimate) -> Option<String> {
        match self {
            PointsUnit::Field(name) => {
                let name = name.trim();
                Some(match estimate {
                    Estimate::Value(value) if value.is_finite() => {
                        let amount = decimal_text(micro(value));
                        let unit = if name.is_empty() && amount == "1" {
                            "point"
                        } else if name.is_empty() {
                            "points"
                        } else {
                            name
                        };
                        format!("{amount} {unit}")
                    }
                    Estimate::Value(_) | Estimate::Absent | Estimate::Invalid => {
                        UNKNOWN_ESTIMATE.to_owned()
                    }
                    Estimate::Null => NO_ESTIMATE.to_owned(),
                })
            }
            PointsUnit::Issues | PointsUnit::None | PointsUnit::Unsupported => None,
        }
    }

    /// The total of one set of issues.
    pub fn total(&self, estimates: &[Estimate]) -> PointsTotal {
        self.render(Sum::of(self, estimates), None)
    }

    /// The amount of `part` of `all` issues, such as the matching issues of a
    /// filter or the done issues of a sprint. The notes and the counts of missing
    /// estimates describe `all`.
    pub fn part(&self, part: &[Estimate], all: &[Estimate]) -> PointsTotal {
        self.render(Sum::of(self, part), Some(Sum::of(self, all)))
    }

    fn render(&self, sum: Sum, all: Option<Sum>) -> PointsTotal {
        match self {
            PointsUnit::None => PointsTotal {
                text: "No points: this board has no estimate field".to_owned(),
                ..PointsTotal::default()
            },
            PointsUnit::Unsupported => PointsTotal {
                text: "Points are not shown: this app does not know the board's estimate type"
                    .to_owned(),
                ..PointsTotal::default()
            },
            PointsUnit::Issues => {
                let value_text = match all {
                    Some(all) => format!("{} of {}", sum.issues, all.issues),
                    None => sum.issues.to_string(),
                };
                let unit = if all.is_none() && sum.issues == 1 {
                    "issue"
                } else {
                    "issues"
                };
                PointsTotal {
                    value_text: value_text.clone(),
                    unit_text: unit.to_owned(),
                    text: format!("{value_text} {unit}"),
                    counted: sum.issues,
                    supported: true,
                    ..PointsTotal::default()
                }
            }
            PointsUnit::Field(name) => {
                let name = name.trim();
                let mut unit_text = if name.is_empty() {
                    "points".to_owned()
                } else {
                    name.to_owned()
                };
                let value_text = match all {
                    Some(all) => format!(
                        "{} of {}",
                        decimal_text(sum.micros),
                        decimal_text(all.micros)
                    ),
                    None => decimal_text(sum.micros),
                };
                if all.is_none() && name.is_empty() && value_text == "1" {
                    unit_text = "point".to_owned();
                }
                let mut text = format!("{value_text} {unit_text}");
                let whole = all.unwrap_or(sum);
                let note_text = notes(whole).join(", ");
                if !note_text.is_empty() {
                    text.push_str(", ");
                    text.push_str(&note_text);
                }
                PointsTotal {
                    value_text,
                    unit_text,
                    text,
                    note_text,
                    counted: sum.counted,
                    no_estimate: whole.no_estimate,
                    unknown: whole.unknown,
                    supported: true,
                }
            }
        }
    }
}

/// One set of estimates, added up.
#[derive(Debug, Clone, Copy, Default)]
struct Sum {
    /// The amount in millionths.
    micros: i128,
    /// The issues that added a known number.
    counted: usize,
    /// The issues whose estimate is `null`.
    no_estimate: usize,
    /// The issues whose estimate is absent or unreadable.
    unknown: usize,
    /// Every issue of the set.
    issues: usize,
}

impl Sum {
    fn of(unit: &PointsUnit, estimates: &[Estimate]) -> Sum {
        let mut sum = Sum::default();
        for estimate in estimates {
            sum.issues += 1;
            match unit {
                PointsUnit::Issues => sum.counted += 1,
                PointsUnit::Field(_) => match estimate {
                    Estimate::Value(value) if value.is_finite() => {
                        sum.counted += 1;
                        sum.micros += micro(*value);
                    }
                    Estimate::Value(_) => sum.unknown += 1,
                    Estimate::Null => sum.no_estimate += 1,
                    Estimate::Absent | Estimate::Invalid => sum.unknown += 1,
                },
                PointsUnit::None | PointsUnit::Unsupported => {}
            }
        }
        sum
    }
}

/// One set's points, in words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PointsTotal {
    /// The amount as text: `14`, `0.3`, `8 of 12`, or empty when there are no
    /// points to show.
    pub value_text: String,
    /// The unit as text: `Story Points`, `points`, `issues`, or empty.
    pub unit_text: String,
    /// The whole line: the amount, the unit and what it does not count.
    pub text: String,
    /// Only what it does not count: `1 issue has no estimate`, or empty.
    pub note_text: String,
    /// The issues that added a known number.
    pub counted: usize,
    /// The issues of the whole set that have no estimate.
    pub no_estimate: usize,
    /// The issues of the whole set whose estimate is not known.
    pub unknown: usize,
    /// True when the board has a unit that this app can show.
    pub supported: bool,
}

/// `1 issue has no estimate`, `3 issues have no estimate`, and the unknown part.
fn notes(sum: Sum) -> Vec<String> {
    let mut notes = Vec::new();
    if sum.no_estimate == 1 {
        notes.push("1 issue has no estimate".to_owned());
    } else if sum.no_estimate > 1 {
        notes.push(format!("{} issues have no estimate", sum.no_estimate));
    }
    if sum.unknown == 1 {
        notes.push("1 estimate is not known".to_owned());
    } else if sum.unknown > 1 {
        notes.push(format!("{} estimates are not known", sum.unknown));
    }
    notes
}

/// A finite number as millionths, rounded. It is only called for finite values.
fn micro(value: f64) -> i128 {
    let scaled = (value * SCALE as f64).round();
    if scaled.is_finite() {
        scaled as i128
    } else {
        0
    }
}

/// A number of millionths as people read it: `14`, `2.5`, `0.3` or `-1.25`.
fn decimal_text(micros: i128) -> String {
    let scale = SCALE.unsigned_abs();
    let sign = if micros < 0 { "-" } else { "" };
    let abs = micros.unsigned_abs();
    let whole = abs / scale;
    let fraction = abs % scale;
    if fraction == 0 {
        return format!("{sign}{whole}");
    }
    let mut digits = format!("{fraction:06}");
    while digits.ends_with('0') {
        digits.pop();
    }
    format!("{sign}{whole}.{digits}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: Option<&str>) -> PointsUnit {
        PointsUnit::of(&Estimation {
            kind: EstimationType::Field,
            field_id: Some("customfield_1".to_owned()),
            field_name: name.map(str::to_owned),
        })
    }

    fn value(value: f64) -> Estimate {
        Estimate::Value(value)
    }

    #[test]
    fn the_unit_comes_from_the_board_and_an_unknown_kind_is_not_guessed() {
        assert_eq!(
            field(Some("Story Points")),
            PointsUnit::Field("Story Points".to_owned())
        );
        assert_eq!(
            PointsUnit::of(&Estimation {
                kind: EstimationType::IssueCount,
                field_id: None,
                field_name: None,
            }),
            PointsUnit::Issues
        );
        assert_eq!(
            PointsUnit::of(&Estimation {
                kind: EstimationType::None,
                field_id: None,
                field_name: None,
            }),
            PointsUnit::None
        );
        assert_eq!(
            PointsUnit::of(&Estimation {
                kind: EstimationType::Other("time".to_owned()),
                field_id: None,
                field_name: None,
            }),
            PointsUnit::Unsupported
        );
        assert_eq!(field(None).label(), "points");
        assert_eq!(field(Some("Story Points")).label(), "Story Points");
        assert_eq!(PointsUnit::Issues.label(), "issues");
        assert_eq!(PointsUnit::None.label(), "");
        assert_eq!(PointsUnit::Unsupported.label(), "");
    }

    #[test]
    fn missing_zero_and_decimals_each_have_their_own_words() {
        let unit = field(None);
        assert_eq!(unit.card_text(value(3.0)).unwrap(), "3");
        assert_eq!(unit.card_text(value(0.0)).unwrap(), "0");
        assert_eq!(unit.card_text(value(2.5)).unwrap(), "2.5");
        assert_eq!(unit.card_text(Estimate::Null).unwrap(), NO_ESTIMATE);
        assert_eq!(unit.card_text(Estimate::Absent).unwrap(), UNKNOWN_ESTIMATE);
        assert_eq!(unit.card_text(Estimate::Invalid).unwrap(), UNKNOWN_ESTIMATE);
        assert_eq!(unit.access_text(value(1.0)).unwrap(), "1 point");
        assert_eq!(unit.access_text(value(2.5)).unwrap(), "2.5 points");
        assert_eq!(
            field(Some("Story Points")).access_text(value(3.0)).unwrap(),
            "3 Story Points"
        );
        assert_eq!(unit.access_text(Estimate::Null).unwrap(), NO_ESTIMATE);
    }

    #[test]
    fn decimals_add_without_float_errors() {
        let unit = field(None);
        let total = unit.total(&[value(0.1), value(0.2)]);
        assert_eq!(total.value_text, "0.3");
        assert_eq!(total.text, "0.3 points");
        assert_eq!(unit.total(&[value(1.1), value(2.2)]).value_text, "3.3");
        assert_eq!(unit.total(&[value(0.5), value(0.5)]).value_text, "1");
        assert_eq!(
            unit.total(&[Estimate::Null, value(2.5)]).text,
            "2.5 points, 1 issue has no estimate"
        );
    }

    #[test]
    fn a_total_counts_known_numbers_and_names_what_it_leaves_out() {
        let unit = field(None);
        let total = unit.total(&[
            value(3.0),
            value(5.0),
            Estimate::Null,
            Estimate::Absent,
            Estimate::Invalid,
            value(0.0),
        ]);
        assert_eq!(total.value_text, "8");
        assert_eq!(total.counted, 3);
        assert_eq!(total.no_estimate, 1);
        assert_eq!(total.unknown, 2);
        assert_eq!(
            total.text,
            "8 points, 1 issue has no estimate, 2 estimates are not known"
        );
        // Nothing is dropped: an all-missing set still says what is missing.
        let empty = unit.total(&[Estimate::Null, Estimate::Null]);
        assert_eq!(empty.value_text, "0");
        assert_eq!(empty.text, "0 points, 2 issues have no estimate");
    }

    #[test]
    fn a_part_shows_both_amounts_and_the_notes_of_the_whole_set() {
        let unit = field(None);
        let all = [value(3.0), value(5.0), Estimate::Null];
        let part = unit.part(&[value(3.0)], &all);
        assert_eq!(part.value_text, "3 of 8");
        assert_eq!(part.counted, 1);
        assert_eq!(
            part.no_estimate, 1,
            "the count is of the whole set, like the note"
        );
        assert_eq!(part.text, "3 of 8 points, 1 issue has no estimate");
        let empty = unit.part(&[], &all);
        assert_eq!(empty.value_text, "0 of 8");
    }

    #[test]
    fn an_issue_count_board_counts_issues_and_has_no_amount_for_one_issue() {
        let unit = PointsUnit::Issues;
        let total = unit.total(&[Estimate::Null, value(5.0), Estimate::Absent]);
        assert_eq!(total.value_text, "3");
        assert_eq!(total.text, "3 issues");
        assert_eq!(total.counted, 3);
        assert_eq!(total.no_estimate, 0);
        assert_eq!(unit.total(&[Estimate::Null]).text, "1 issue");
        assert_eq!(unit.card_text(value(5.0)), None);
        assert_eq!(unit.access_text(value(5.0)), None);
        assert_eq!(
            unit.part(&[Estimate::Null], &[Estimate::Null, value(1.0)])
                .text,
            "1 of 2 issues"
        );
    }

    #[test]
    fn no_estimates_and_an_unknown_kind_show_no_points_and_say_why() {
        let none = PointsUnit::None.total(&[value(3.0)]);
        assert!(!none.supported);
        assert_eq!(none.value_text, "");
        assert_eq!(none.text, "No points: this board has no estimate field");
        assert_eq!(PointsUnit::None.card_text(value(3.0)), None);
        let unsupported = PointsUnit::Unsupported.total(&[value(3.0)]);
        assert!(!unsupported.supported);
        assert_eq!(
            unsupported.text,
            "Points are not shown: this app does not know the board's estimate type"
        );
        assert_eq!(PointsUnit::Unsupported.card_text(value(3.0)), None);
    }

    #[test]
    fn a_named_field_keeps_its_name_and_generic_points_take_a_plural() {
        let named = field(Some("Story Points"));
        assert_eq!(named.total(&[value(1.0)]).text, "1 Story Points");
        let generic = field(None);
        assert_eq!(generic.total(&[value(1.0)]).text, "1 point");
        assert_eq!(generic.total(&[]).text, "0 points");
    }

    #[test]
    fn decimal_text_reads_millionths() {
        assert_eq!(decimal_text(0), "0");
        assert_eq!(decimal_text(1_000_000), "1");
        assert_eq!(decimal_text(2_500_000), "2.5");
        assert_eq!(decimal_text(300_000), "0.3");
        assert_eq!(decimal_text(-1_250_000), "-1.25");
        assert_eq!(decimal_text(1), "0.000001");
    }
}
