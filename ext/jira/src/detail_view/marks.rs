//! The small marks beside the words of the details pane: the dot of a status or a priority, and the
//! circle with a person's initials. A mark never stands alone: the words beside it say the same.
//!
//! Nobody and an unknown person have their own marks, never someone's initials. No picture is loaded.

use nsh_core::prelude::*;
use serde_json::Value;

use crate::store::name::fnv1a;
use crate::views::StatusKind;
use crate::views::text::status_kind;

/// How many colors a circle can have: `avatar-1` to `avatar-6` in `theme.json`.
const TONES: u64 = 6;

/// What a mark shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum MarkKind {
    /// The status icon of `status`.
    Status,
    /// The dot of `level`.
    Priority,
    /// A circle with `initials`, in the color `tone`.
    Person,
    /// Nobody, such as an issue with no assignee.
    Nobody,
    /// Someone, or perhaps nobody: it is not known.
    UnknownPerson,
}

/// Where a priority is in the site's own order. proji never ranks by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PropEnum)]
pub enum PriorityLevel {
    /// The first one.
    Top,
    /// Above the middle.
    High,
    /// The middle, or the only one.
    Middle,
    /// Below the middle.
    Low,
    /// The priority, or its place, is not known.
    Unknown,
}

/// One mark. Only the fields that `kind` names count.
#[derive(Debug, Clone, PartialEq, Eq, JsObject)]
pub struct Mark {
    /// What it shows.
    pub kind: MarkKind,
    /// For a status.
    pub status: StatusKind,
    /// For a priority.
    pub level: PriorityLevel,
    /// For a person: one or two letters. Empty if the name has none: then the circle has a person icon.
    pub initials: String,
    /// For a person: the color, from 1 to 6. The same account always has the same one.
    pub tone: u32,
}

impl Mark {
    fn of(kind: MarkKind) -> Self {
        Self {
            kind,
            status: StatusKind::Unknown,
            level: PriorityLevel::Unknown,
            initials: String::new(),
            tone: 1,
        }
    }

    /// The mark of a status category, as Jira names it.
    pub fn status(category: Option<&str>) -> Self {
        Self {
            status: status_kind(category),
            ..Self::of(MarkKind::Status)
        }
    }

    /// The mark of a priority ID. `order` is the site's IDs, the first one first.
    pub fn priority(id: Option<&str>, order: &[String]) -> Self {
        let place = id.and_then(|id| order.iter().position(|one| one == id));
        Self {
            level: place.map_or(PriorityLevel::Unknown, |place| level(place, order.len())),
            ..Self::of(MarkKind::Priority)
        }
    }

    /// Nobody.
    pub fn nobody() -> Self {
        Self::of(MarkKind::Nobody)
    }

    /// The mark of a person. The color comes from the account, so that a new name keeps it, or from
    /// the name if the account is not known.
    pub fn person(account: Option<&str>, name: Option<&str>) -> Self {
        let name = name.unwrap_or_default();
        if name.trim().is_empty() {
            return Self::of(MarkKind::UnknownPerson);
        }
        let from = account.filter(|id| !id.is_empty()).unwrap_or(name);
        let tone = fnv1a(from.as_bytes()) % TONES + 1;
        Self {
            initials: initials(name),
            tone: u32::try_from(tone).unwrap_or(1),
            ..Self::of(MarkKind::Person)
        }
    }

    /// The mark of a saved person (`{accountId, displayName}`, or `null` for nobody). `None` is a
    /// person that Jira did not send.
    pub(super) fn saved_person(value: Option<&Value>) -> Self {
        let text = |key| value.and_then(|v| v.get(key)).and_then(Value::as_str);
        match value {
            Some(Value::Null) => Self::nobody(),
            _ => Self::person(text("accountId"), text("displayName")),
        }
    }
}

/// The first is the top, the exact middle is the middle, and the others are above or below it.
fn level(place: usize, count: usize) -> PriorityLevel {
    let last = count.saturating_sub(1);
    match (place * 2).cmp(&last) {
        std::cmp::Ordering::Equal => PriorityLevel::Middle,
        std::cmp::Ordering::Greater => PriorityLevel::Low,
        std::cmp::Ordering::Less if place == 0 => PriorityLevel::Top,
        std::cmp::Ordering::Less => PriorityLevel::High,
    }
}

/// The first letter of the first and of the last word. A word in brackets, such as `(Contractor)`,
/// counts only if there is no other. Empty if there is no letter or digit.
fn initials(name: &str) -> String {
    let first = |word: &str| {
        let letter = word.chars().find(|c| c.is_alphanumeric())?;
        letter.to_uppercase().next()
    };
    let mut letters: Vec<char> = name
        .split_whitespace()
        .filter(|word| !word.starts_with(['(', '[']))
        .filter_map(first)
        .collect();
    if letters.is_empty() {
        letters = name.split_whitespace().filter_map(first).collect();
    }
    match letters.as_slice() {
        [] => String::new(),
        [one] => one.to_string(),
        [first, .., last] => format!("{first}{last}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn initials_are_the_first_letters_of_the_first_and_last_word() {
        for (name, want) in [
            ("Ada Example", "AE"),
            ("Ada B. Example", "AE"),
            ("ada", "A"),
            ("  élodie   ångström ", "ÉÅ"),
            ("Ada Example (Contractor)", "AE"),
            ("\"Sam\" O'Sample", "SO"),
            ("山田 太郎", "山太"),
            ("(Contractor)", "C"),
            ("", ""),
            (" - ", ""),
        ] {
            assert_eq!(initials(name), want, "{name}");
        }
    }

    #[test]
    fn a_person_keeps_the_color_of_the_account_and_nobody_and_unknown_have_no_initials() {
        let ada = Mark::person(Some("acc-1"), Some("Ada Example"));
        assert_eq!((ada.kind, ada.initials.as_str()), (MarkKind::Person, "AE"));
        assert_eq!(Mark::person(Some("acc-1"), Some("New Name")).tone, ada.tone);
        for id in 0..50 {
            let tone = Mark::person(Some(&format!("acc-{id}")), Some("A")).tone;
            assert!((1..=6).contains(&tone));
        }
        // A name with no letter is still a known person.
        let dash = Mark::person(Some("acc-1"), Some("-"));
        assert_eq!(
            (dash.kind, dash.initials.as_str(), dash.tone),
            (MarkKind::Person, "", ada.tone)
        );
        assert_eq!(
            Mark::person(None, Some("Ada")),
            Mark::person(Some(""), Some("Ada"))
        );
        for (value, kind) in [
            (Some(json!(null)), MarkKind::Nobody),
            (None, MarkKind::UnknownPerson),
            (
                Some(json!({"accountId": "acc-1", "displayName": null})),
                MarkKind::UnknownPerson,
            ),
        ] {
            let mark = Mark::saved_person(value.as_ref());
            assert_eq!((mark.kind, mark.initials.as_str()), (kind, ""));
        }
    }

    #[test]
    fn a_priority_level_is_its_place_in_the_sites_order_not_its_name() {
        use PriorityLevel::{High, Low, Middle, Top, Unknown};
        for want in [
            &[][..],
            &[Middle],
            &[Top, Low],
            &[Top, Middle, Low],
            &[Top, High, Low, Low],
            &[Top, High, Middle, Low, Low],
        ] {
            let order: Vec<String> = (0..want.len()).map(|id| id.to_string()).collect();
            let got: Vec<_> = order
                .iter()
                .map(|id| Mark::priority(Some(id), &order).level)
                .collect();
            assert_eq!(got, want);
            assert_eq!(Mark::priority(Some("x"), &order).level, Unknown);
            assert_eq!(Mark::priority(None, &order).level, Unknown);
        }
    }
}
