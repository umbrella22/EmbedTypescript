//! ESP32-S31 application backend for the dangoOS native loader.
mod image;
use crate::{aot, native, BuildOptions, Result, TargetInstall};
#[cfg(feature = "mosaico-usb")]
pub(crate) use image::validate_abi;
pub(crate) use image::{inspect, MAX_IMAGE};
use std::path::PathBuf;
pub const RUST_TARGET: &str = "riscv32imafc-unknown-none-elf";
pub use crate::profile::HOST_ABI as ABI_VERSION;

fn cache_name() -> String {
    format!("s31-abi{ABI_VERSION}")
}

pub fn check_toolchain(install: TargetInstall) -> Result<PathBuf> {
    let cache = native::cache_dir(&cache_name())?;
    native::ensure_target(&cache, RUST_TARGET, install)
        .map_err(|error| format!("S31 toolchain in {}: {error}", cache.display()))
}

pub(crate) fn link(
    lowered: &aot::Lowered,
    options: &BuildOptions,
    install: TargetInstall,
) -> Result<Vec<u8>> {
    // Build a zero-based shared ELF with no imported symbols or TLS. The packer
    // translates the linker's relative relocations to loader fixups.
    let flags = [
        "-Crelocation-model=pic",
        "-Clink-arg=--shared",
        "-Clink-arg=-Bsymbolic",
        "-Clink-arg=--no-undefined",
        "-Clink-arg=--no-relax",
        "-Clink-arg=-eapp_entry",
        "-Clink-arg=-zmax-page-size=64",
        "-Clink-arg=-znorelro",
        "-Cforce-unwind-tables=no",
        "-Clink-arg=--gc-sections",
        "-Clink-arg=--hash-style=sysv",
    ];
    let project = native::Project {
        name: &cache_name(),
        target: RUST_TARGET,
        flags: &flags,
        artifact: "s31-native-module",
        manifest: include_str!("module/Cargo.toml"),
        lock: include_str!("module/Cargo.lock"),
        files: &[
            ("build.rs", include_str!("module/build.rs")),
            ("sections.ld", include_str!("module/sections.ld")),
            ("src/main.rs", include_str!("module/main.rs")),
            (
                "src/bridge.rs",
                include_str!("../../../runtime/src/bridge.rs"),
            ),
        ],
    };
    image::pack(&project.build(lowered, options, install)?)
}
