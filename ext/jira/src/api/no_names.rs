//! For unit tests: a resolver that knows no names. Local test servers have IP addresses, which need
//! no resolver.

use reqwest::dns::{Name, Resolve, Resolving};

pub(super) struct NoNames;

impl Resolve for NoNames {
    fn resolve(&self, _: Name) -> Resolving {
        Box::pin(async { Err("unit tests resolve no names".into()) })
    }
}
