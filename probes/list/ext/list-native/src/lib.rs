//! The Rust side of the list probe: the fake issues, and what a scripted measurement run needs
//! from the machine (its settings, a file to write, the Mac model).

mod changes;
mod combine;
mod dataset;
mod feed;
mod fixture;
mod list_state;
mod measurement;
mod model;
mod model_test;
mod read_control;
mod row_view;
mod run;
mod rust_list;
mod store;
mod store_test;
mod worker;

use nsh_core::prelude::*;

use fixture::Fixture;
use run::Probe;

#[native_module("list-native")]
fn native(registry: &mut Registry) {
    registry
        .module::<Fixture>()
        .module::<feed::Background>()
        .class::<feed::Feed>()
        .module::<Probe>()
        .module::<measurement::Measurement>()
        .register::<rust_list::RustList>()
        .module::<model_test::ModelTest>();
}
