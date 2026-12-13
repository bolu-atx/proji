//! The keyboard targets of the Sprint board (story 7.3: "`←`/`→` move between
//! columns, and `j`/`k` move between cards").
//!
//! The lanes are the board's columns in their order, then the unmapped, unknown
//! and not-available groups, in that order. Within a lane, next and previous move
//! by one card. Across lanes, the next or previous lane that is not empty is
//! used, at the same place, or at its last card when it is shorter.
//!
//! After a read, the selected card is followed by its ID, so it keeps the focus
//! wherever it moved. When its ID is gone, the nearest card is the one at its
//! place in its lane (or the last one of that lane), then the same in a lane
//! further away. With nothing selected, the first card is selected.

use crate::agile::board::{BoardSelection, Card, SelectedCard};

/// Numbers the cards in their lanes and gives each one its four targets.
pub(crate) fn assign(lanes: &mut [Vec<Card>]) {
    let ids: Vec<Vec<String>> = lanes
        .iter()
        .map(|cards| cards.iter().map(|card| card.id.clone()).collect())
        .collect();
    for (lane, cards) in lanes.iter_mut().enumerate() {
        for (place, card) in cards.iter_mut().enumerate() {
            card.lane = lane;
            card.place = place;
            card.next = ids[lane].get(place + 1).cloned();
            card.previous = place
                .checked_sub(1)
                .and_then(|before| ids[lane].get(before).cloned());
            card.next_lane = cross(&ids, lane, place, true);
            card.previous_lane = cross(&ids, lane, place, false);
        }
    }
}

/// The card in the next (`forward`) or previous lane that is not empty, at the
/// same place or at its last card.
fn cross(ids: &[Vec<String>], lane: usize, place: usize, forward: bool) -> Option<String> {
    let mut at = if forward {
        lane + 1
    } else {
        lane.checked_sub(1)?
    };
    while at < ids.len() {
        if let Some(cards) = ids.get(at).filter(|cards| !cards.is_empty()) {
            let place = place.min(cards.len() - 1);
            return cards.get(place).cloned();
        }
        at = if forward { at + 1 } else { at.checked_sub(1)? };
    }
    None
}

/// What to select after a read.
pub(crate) fn select(lanes: &[Vec<Card>], selected: Option<&SelectedCard>) -> BoardSelection {
    let found = selected.and_then(|selected| {
        lanes.iter().enumerate().find_map(|(lane, cards)| {
            cards
                .iter()
                .position(|card| card.id == selected.id)
                .map(|place| (lane, place))
        })
    });
    let place = match (found, selected) {
        (Some(place), _) => Some(place),
        (None, Some(selected)) => nearest(lanes, selected.lane, selected.index),
        (None, None) => first(lanes),
    };
    match place {
        Some((lane, place)) => BoardSelection {
            id: lanes[lane].get(place).map(|card| card.id.clone()),
            lane: Some(lane),
            index: Some(place),
        },
        None => BoardSelection {
            id: None,
            lane: None,
            index: None,
        },
    }
}

/// The first card of the first lane that is not empty.
fn first(lanes: &[Vec<Card>]) -> Option<(usize, usize)> {
    lanes
        .iter()
        .position(|cards| !cards.is_empty())
        .map(|lane| (lane, 0))
}

/// The nearest card to a place in a lane: the same lane at that place (or its
/// last card), else the next lanes and then the previous ones.
fn nearest(lanes: &[Vec<Card>], lane: usize, place: usize) -> Option<(usize, usize)> {
    if let Some(cards) = lanes.get(lane).filter(|cards| !cards.is_empty()) {
        return Some((lane, place.min(cards.len() - 1)));
    }
    for distance in 1..=lanes.len() {
        for at in [lane.checked_add(distance), lane.checked_sub(distance)] {
            let Some(at) = at.filter(|&at| at < lanes.len()) else {
                continue;
            };
            if let Some(cards) = lanes.get(at).filter(|cards| !cards.is_empty()) {
                return Some((at, place.min(cards.len() - 1)));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str) -> Card {
        Card {
            id: id.to_owned(),
            key: format!("APP-{id}"),
            title: String::new(),
            status: String::new(),
            fields: Default::default(),
            blocked: None,
            blocked_unknown: None,
            blocking: None,
            pulls: None,
            epic: String::new(),
            points: None,
            assignee: String::new(),
            move_note: None,
            lane: 0,
            place: 0,
            next: None,
            previous: None,
            next_lane: None,
            previous_lane: None,
            name: String::new(),
        }
    }

    fn lanes(lanes: &[&[&str]]) -> Vec<Vec<Card>> {
        lanes
            .iter()
            .map(|ids| ids.iter().map(|id| card(id)).collect())
            .collect()
    }

    #[test]
    fn next_and_previous_stay_in_their_lane() {
        let mut board = lanes(&[&["a", "b", "c"]]);
        assign(&mut board);
        let cards = &board[0];
        assert_eq!(cards[0].next.as_deref(), Some("b"));
        assert_eq!(cards[0].previous, None);
        assert_eq!(cards[1].next.as_deref(), Some("c"));
        assert_eq!(cards[1].previous.as_deref(), Some("a"));
        assert_eq!(cards[2].next, None);
        assert_eq!(cards[2].lane, 0);
        assert_eq!(cards[2].place, 2);
    }

    #[test]
    fn a_crossing_skips_empty_lanes_and_keeps_the_place_or_takes_the_last_card() {
        let mut board = lanes(&[&["a", "b"], &[], &["c", "d", "e"], &[], &["f"]]);
        assign(&mut board);
        // From place 1 of the first lane: the next lane with cards is 2, place 1.
        assert_eq!(board[0][1].next_lane.as_deref(), Some("d"));
        // From place 1 of that lane: the next lane with cards is 4, and it is
        // shorter, so its last card.
        assert_eq!(board[2][1].next_lane.as_deref(), Some("f"));
        assert_eq!(board[2][1].previous_lane.as_deref(), Some("b"));
        // The first lane has no previous one.
        assert_eq!(board[0][0].previous_lane, None);
        // The last lane has no next one.
        assert_eq!(board[4][0].next_lane, None);
    }

    #[test]
    fn a_selected_card_is_followed_by_its_id_even_after_it_moved() {
        let mut board = lanes(&[&["a", "b"], &[], &["c"]]);
        assign(&mut board);
        let selected = SelectedCard {
            id: "c".to_owned(),
            lane: 0,
            index: 0,
        };
        let selection = select(&board, Some(&selected));
        assert_eq!(selection.id.as_deref(), Some("c"));
        assert_eq!(selection.lane, Some(2));
        assert_eq!(selection.index, Some(0));
    }

    #[test]
    fn a_gone_card_leaves_the_nearest_one_in_its_lane_or_a_lane_near_it() {
        let mut board = lanes(&[&["a", "b"], &[], &["c", "d", "e"]]);
        assign(&mut board);
        // Its lane still has cards: the same place, clamped to the last one.
        let gone = SelectedCard {
            id: "x".to_owned(),
            lane: 0,
            index: 5,
        };
        assert_eq!(select(&board, Some(&gone)).id.as_deref(), Some("b"));
        // Its lane is empty: the next lane with cards, at its place.
        let empty_lane = SelectedCard {
            id: "x".to_owned(),
            lane: 1,
            index: 1,
        };
        let selection = select(&board, Some(&empty_lane));
        assert_eq!(selection.id.as_deref(), Some("d"));
        assert_eq!(selection.lane, Some(2));
    }

    #[test]
    fn with_nothing_selected_the_first_card_is_selected() {
        let mut board = lanes(&[&[], &["a"], &["b"]]);
        assign(&mut board);
        let selection = select(&board, None);
        assert_eq!(selection.id.as_deref(), Some("a"));
        assert_eq!(selection.lane, Some(1));
        assert_eq!(selection.index, Some(0));
    }

    #[test]
    fn an_empty_board_selects_nothing() {
        let mut board = lanes(&[&[], &[]]);
        assign(&mut board);
        let selection = select(&board, None);
        assert_eq!(selection.id, None);
        assert_eq!(selection.lane, None);
        assert_eq!(selection.index, None);
        let gone = SelectedCard {
            id: "x".to_owned(),
            lane: 0,
            index: 0,
        };
        assert_eq!(select(&board, Some(&gone)).id, None);
    }
}
