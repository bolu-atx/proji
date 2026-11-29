//! The Rust side of the timeline probe: the fake issues with dates, the tree, the blocker links,
//! and the frames TSX draws. It never ships in the app.
//!
//! The real timeline (story 5.1) reuses `day`, `zoom`, `dates`, `tree`, `links` and `draw`; the
//! `Timeline` class here is the probe's own screen.

mod dates;
mod day;
mod draw;
mod links;
mod rows;
mod tree;
mod view;
mod zoom;

mod rng;

#[cfg(test)]
mod day_test;
#[cfg(test)]
mod display_test;
#[cfg(test)]
mod draw_test;
#[cfg(test)]
mod view_test;

use nsh_core::prelude::*;

#[native_module("timeline-native")]
fn native(registry: &mut Registry) {
    registry.class::<view::Timeline>();
}
