//! Allocation-using, executor-neutral runtime for checked EmbedTS programs.
//! No global allocator, panic handler, display driver, OS or USB stack.
#![no_std]
#![allow(async_fn_in_trait)]
extern crate alloc;
use embedts_device::{abi, wire as device_wire};
pub mod bridge;
pub mod instance;
mod number;
pub mod sdk;
pub use embedts_device::view_wire;
