//! Shared, checkout-independent Cargo driver. Delivery backends own flags and entry points.
mod toolchain;
use crate::{aot, workspace::RustModule, BuildOptions, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};
pub(crate) use toolchain::ensure_target;
pub use toolchain::TargetInstall;

const RUNTIME: &[(&str, &str)] = &[
    (
        "src/instance.rs",
        include_str!("../../../runtime/src/instance.rs"),
    ),
    (
        "src/number.rs",
        include_str!("../../../runtime/src/number.rs"),
    ),
    (
        "src/device.rs",
        include_str!("../../../runtime/src/device.rs"),
    ),
    (
        "src/device_wire.rs",
        include_str!("../../../device/src/wire.rs"),
    ),
    ("src/sdk.rs", include_str!("../../../runtime/src/sdk.rs")),
    (
        "src/reactive.rs",
        include_str!("../../../runtime/src/reactive.rs"),
    ),
    (
        "src/scene.rs",
        include_str!("../../../runtime/src/scene.rs"),
    ),
    ("src/view.rs", include_str!("../../../runtime/src/view.rs")),
    (
        "src/view_wire.rs",
        include_str!("../../../device/src/view_wire.rs"),
    ),
    ("src/abi.rs", include_str!("../../../device/src/abi.rs")),
];
pub(crate) fn cache_dir(name: &str) -> Result<PathBuf> {
    let cargo_home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::home_dir().map(|home| home.join(".cargo")))
        .ok_or("set CARGO_HOME to a writable directory for native builds")?;
    let cargo_home = std::path::absolute(cargo_home).map_err(|e| e.to_string())?;
    Ok(cargo_home.join("embedts").join(name))
}

fn cargo_manifest(template: &str, modules: &[RustModule]) -> Result<String> {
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
    Ok(template.replace(
        "[profile.release]",
        &format!("{declarations}[profile.release]"),
    ))
}

pub(crate) struct Project<'a> {
    pub name: &'a str,
    pub target: &'a str,
    pub flags: &'a [&'a str],
    pub artifact: &'a str,
    pub manifest: &'a str,
    pub lock: &'a str,
    pub files: &'a [(&'a str, &'a str)],
}

impl Project<'_> {
    pub fn write_sources(&self, root: &Path, manifest: &str, rust: &str) -> Result<()> {
        fs::create_dir_all(root.join("src")).map_err(|e| e.to_string())?;
        for &(path, contents) in RUNTIME
            .iter()
            .chain(self.files)
            .chain(&[("Cargo.toml", manifest), ("src/app.rs", rust)])
        {
            write_if_changed(&root.join(path), contents).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    pub fn build(
        &self,
        lowered: &aot::Lowered,
        options: &BuildOptions,
        install: TargetInstall,
    ) -> Result<Vec<u8>> {
        let manifest = cargo_manifest(self.manifest, &lowered.rust_modules)?;
        let pure = lowered.rust_modules.is_empty();
        let mut cache = cache_dir(self.name)?;
        if !pure {
            let digest = Sha256::new()
                .chain_update(&manifest)
                .chain_update(self.lock)
                .finalize();
            let digest: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
            cache.set_file_name(format!("{}-rust-{digest}", self.name));
        }
        ensure_target(&cache, self.target, install)?;
        // Keep the lock through artifact read: two builders must not collect each other's program.
        let lock = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(cache.join("build.lock"))
            .map_err(|e| e.to_string())?;
        lock.lock().map_err(|e| e.to_string())?;
        let cargo_lock = cache.join("Cargo.lock");
        if pure || !cargo_lock.exists() {
            write_if_changed(&cargo_lock, self.lock).map_err(|e| e.to_string())?;
        }
        self.write_sources(&cache, &manifest, &lowered.source)?;
        let target_dir = cache.join("target");
        let mut cargo = cargo_command(&cache);
        cargo
            .arg("build")
            .env("CARGO_ENCODED_RUSTFLAGS", self.flags.join("\x1f"))
            .env(
                "CARGO_BUILD_BUILD_DIR",
                cache.with_file_name(format!("{}-cargo", self.name)),
            );
        if lowered.scenes {
            cargo.args(["--features", "scene"]);
        }
        if lowered.services.standard.contains("view.canvas") {
            cargo.args(["--features", "view-canvas"]);
        }
        if pure || options.locked {
            cargo.arg("--locked");
        }
        if options.offline {
            cargo.arg("--offline");
        }
        let result = cargo
            .args(["--release", "--target", self.target, "--target-dir"])
            .arg(&target_dir)
            .output()
            .map_err(|e| format!("could not run Cargo: {e}"))?;
        if !result.status.success() {
            return Err(format!(
                "Cargo failed for {} in {}:\n{}",
                self.target,
                cache.display(),
                String::from_utf8_lossy(&result.stderr)
            ));
        }
        fs::read(
            target_dir
                .join(self.target)
                .join("release")
                .join(self.artifact),
        )
        .map_err(|e| format!("could not read {}: {e}", self.artifact))
    }
}
fn cargo_command(cache: &Path) -> Command {
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(cache)
        .env("RUSTUP_AUTO_INSTALL", "0")
        .env("CARGO_ENCODED_RUSTFLAGS", "")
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
