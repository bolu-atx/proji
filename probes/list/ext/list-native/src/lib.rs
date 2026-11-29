//! The Rust side of the list probe: the fake issues, and what a scripted measurement run needs
//! from the machine (its settings, a file to write, the Mac model).

mod dataset;
mod fixture;
mod list_state;
mod model;
mod model_test;
mod row_view;
mod run;
mod rust_list;

use nsh_core::prelude::*;

use fixture::Fixture;
use run::Probe;

#[native_module("list-native")]
fn native(registry: &mut Registry) {
    registry
        .module::<Fixture>()
        .module::<Probe>()
        .register::<rust_list::RustList>()
        .module::<model_test::ModelTest>();
}
