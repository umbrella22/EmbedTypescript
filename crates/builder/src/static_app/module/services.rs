//! Generated from the checked application declarations.
#![allow(non_camel_case_types, non_snake_case)]
use crate::sdk;

#[allow(dead_code)]
pub(crate) fn finite(error: &'static str, value: f64) -> sdk::Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(error.into())
    }
}

// A declaration is not permission. In particular, absence of a local grant
// must not silently switch a native extension to the JSON transport.
#[allow(dead_code)]
pub(crate) fn require(host: &impl sdk::Host, name: &str, version: u16) -> sdk::Result<()> {
    #[cfg(feature = "local-capabilities")]
    if host.local_supports(name, version) == Some(true) {
        return Ok(());
    }
    Err(alloc::format!("missing service {name} v{version}"))
}
