//! ESP32-S31 application backend for the dangoOS native loader.
mod image;
mod lower;
mod toolchain;

#[cfg(test)]
#[path = "module/number.rs"]
mod number;

pub(crate) use image::validate_abi;
pub(crate) use lower::{lower, Lowered};
pub use toolchain::TargetInstall;

use crate::{
    frontend, with_workspace, workspace::RustModule, BuildOptions, CompiledModule, Result,
};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

pub const RUST_TARGET: &str = "riscv32imafc-unknown-none-elf";
pub const ABI_VERSION: u32 = embedts_device::abi::VERSION;
const MODULE_MANIFEST: &str = include_str!("module/Cargo.toml");
const MODULE_LOCK: &str = include_str!("module/Cargo.lock");

pub(crate) struct CheckedModule {
    pub lowered: Lowered,
    sdk: Option<serde_json::Value>,
    native_sources: Vec<PathBuf>,
}

pub(crate) fn check(input: &Path, options: &BuildOptions) -> Result<CheckedModule> {
    with_workspace(input, options, |workspace, input, temporary| {
        Ok(CheckedModule {
            lowered: frontend::lower_s31(workspace, input, temporary)?,
            sdk: workspace.sdk.clone(),
            native_sources: workspace
                .rust_modules
                .values()
                .map(|module| module.directory.clone())
                .collect(),
        })
    })
}

pub(crate) fn compile(
    input: &Path,
    options: &BuildOptions,
    install: TargetInstall,
) -> Result<CompiledModule> {
    let checked = check(input, options)?;
    let manifest = cargo_manifest(&checked.lowered.rust_modules)?;
    let pure_ts = checked.lowered.rust_modules.is_empty();
    let mut cache = cache_dir()?;
    if !pure_ts {
        let mut identity = Sha256::new();
        identity.update(&manifest);
        identity.update(MODULE_LOCK);
        let digest: String = identity
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        cache.set_file_name(format!("s31-abi{ABI_VERSION}-rust-{digest}"));
    }
    let elf = link_cached(
        &checked.lowered.source,
        &manifest,
        pure_ts,
        &cache,
        options,
        install,
    )
    .map_err(|error| format!("S31 build in {}: {error}", cache.display()))?;
    Ok(CompiledModule {
        bytes: image::pack(&elf)?,
        sdk: checked.sdk,
        native_sources: checked.native_sources,
        services: checked.lowered.services,
    })
}

pub fn check_toolchain(install: TargetInstall) -> Result<PathBuf> {
    let cache = cache_dir()?;
    toolchain::ensure_target(&cache, install)
        .map_err(|error| format!("S31 toolchain in {}: {error}", cache.display()))
}

fn cache_dir() -> Result<PathBuf> {
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")))
        .ok_or("set CARGO_HOME to a writable directory for S31 builds")?;
    let cargo_home = std::path::absolute(cargo_home).map_err(|e| e.to_string())?;
    Ok(cargo_home.join(format!("embedts/s31-abi{ABI_VERSION}")))
}

fn cargo_manifest(modules: &[RustModule]) -> Result<String> {
    let mut declarations = String::new();
    for module in modules {
        use std::fmt::Write;
        let path = module
            .directory
            .to_str()
            .ok_or("Rust package path must be UTF-8")?;
        let path = serde_json::to_string(path).map_err(|error| error.to_string())?;
        writeln!(
            declarations,
            "{} = {{ package = {:?}, path = {path} }}",
            module.alias, module.package
        )
        .unwrap();
    }
    Ok(MODULE_MANIFEST.replace(
        "[profile.release]",
        &format!("{declarations}[profile.release]"),
    ))
}

fn link_cached(
    rust: &str,
    manifest: &str,
    pure_ts: bool,
    cache: &Path,
    options: &BuildOptions,
    install: TargetInstall,
) -> Result<Vec<u8>> {
    toolchain::ensure_target(cache, install)?;
    fs::create_dir_all(cache.join("src")).map_err(|e| e.to_string())?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(cache.join("build.lock"))
        .map_err(|e| e.to_string())?;
    // This includes the final artifact read. Concurrent builders cannot replace
    // each other's generated source or collect the other application's ELF.
    lock.lock().map_err(|e| e.to_string())?;

    let cargo_lock = cache.join("Cargo.lock");
    if pure_ts || !cargo_lock.exists() {
        write_if_changed(&cargo_lock, MODULE_LOCK).map_err(|e| e.to_string())?;
    }
    for (path, contents) in [
        ("Cargo.toml", manifest),
        ("build.rs", include_str!("module/build.rs")),
        ("sections.ld", include_str!("module/sections.ld")),
        ("src/main.rs", include_str!("module/main.rs")),
        ("src/number.rs", include_str!("module/number.rs")),
        ("src/device.rs", include_str!("module/device.rs")),
        (
            "src/device_wire.rs",
            include_str!("../../../device/src/wire.rs"),
        ),
        ("src/sdk.rs", include_str!("module/sdk.rs")),
        ("src/view.rs", include_str!("module/view.rs")),
        (
            "src/view_wire.rs",
            include_str!("../../../ui-rslvgl/src/wire.rs"),
        ),
        ("src/abi.rs", include_str!("../../../device/src/abi.rs")),
        ("src/app.rs", rust),
    ] {
        write_if_changed(&cache.join(path), contents).map_err(|e| e.to_string())?;
    }

    let target = cache.join("target");
    let mut cargo = cargo_command(cache);
    // Keep each generated project's output and lockfile separate. Cargo can
    // reuse common dependency artifacts across those projects.
    cargo.arg("build").env(
        "CARGO_BUILD_BUILD_DIR",
        cache.with_file_name(format!("s31-abi{ABI_VERSION}-cargo")),
    );
    if pure_ts || options.locked {
        cargo.arg("--locked");
    }
    if options.offline {
        cargo.arg("--offline");
    }
    let result = cargo
        .args(["--release", "--target", RUST_TARGET, "--target-dir"])
        .arg(&target)
        .output()
        .map_err(|e| format!("could not run Cargo: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "Cargo failed for {RUST_TARGET}:\n{}",
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    fs::read(target.join(RUST_TARGET).join("release/s31-native-module"))
        .map_err(|e| format!("could not read the linked S31 ELF: {e}"))
}

fn cargo_command(cache: &Path) -> Command {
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
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(cache)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env("CARGO_ENCODED_RUSTFLAGS", flags.join("\x1f"))
        // Both the probe and the build run from the cache, even with a relative CARGO_HOME.
        .env("CARGO_HOME", cache.parent().unwrap().parent().unwrap());
    cargo
}

fn write_if_changed(path: &Path, contents: &str) -> io::Result<()> {
    if !fs::read(path).is_ok_and(|old| old == contents.as_bytes()) {
        let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        file.write_all(contents.as_bytes())?;
        file.persist(path)?;
    }
    Ok(())
}
