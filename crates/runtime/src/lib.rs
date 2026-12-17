//! Allocation-using, executor-neutral runtime for checked EmbedTS programs.
//! No global allocator, panic handler, display driver, OS or USB stack.
#![no_std]
#![allow(async_fn_in_trait)]
extern crate alloc;
#[cfg(feature = "scene")]
use embedts_device::damage;
use embedts_device::{abi, wire as device_wire};
pub mod bridge;
pub mod instance;
mod number;
pub mod sdk;
pub use embedts_device::view_wire;

/// Same sources as the library, embedded by the compiler for standalone targets.
#[cfg(feature = "codegen")]
pub mod codegen {
    use embedts_device::codegen as device;

    pub const BRIDGE: &str = include_str!("bridge.rs");
    pub const SOURCES: &[(&str, &str)] = &[
        ("src/instance.rs", include_str!("instance.rs")),
        ("src/number.rs", include_str!("number.rs")),
        ("src/device.rs", include_str!("device.rs")),
        ("src/device_wire.rs", device::WIRE),
        ("src/sdk.rs", include_str!("sdk.rs")),
        ("src/reactive.rs", include_str!("reactive.rs")),
        ("src/scene.rs", include_str!("scene.rs")),
        ("src/damage.rs", device::DAMAGE),
        ("src/view.rs", include_str!("view.rs")),
        ("src/view_wire.rs", device::VIEW_WIRE),
        ("src/abi.rs", device::ABI),
    ];
}
