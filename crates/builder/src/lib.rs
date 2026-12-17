//! Host-only TypeScript frontend and native application builder.
mod aot;
mod app;
mod contract;
pub use contract::contract;
mod extensions;
mod frontend;
mod inspect;
mod starter;
pub use inspect::inspect;
pub use starter::init;
mod native;
mod preview;
#[cfg(feature = "scope")]
pub use preview::scope::serve as simulate;
pub use preview::{preview, Preview};
mod profile;
mod s31;
mod services;
mod static_app;
mod subset;
#[cfg(feature = "mosaico-usb")]
mod usb;
mod workspace;

use std::path::{Path, PathBuf};

pub type Result<T> = std::result::Result<T, String>;

pub const TSRS_VERSION: &str = "7.1.0-rc.1";
pub const TSRS_COMMIT: &str = "44941eafaae0f862c47d99bc37908b2f20fdb53f";
pub const TYPESCRIPT_VERSION: &str = "7.1.1-rc";
pub const TYPESCRIPT_COMMIT: &str = "75280642094620aaa7fa01077be1f456d0178655";

/// An explicit SDK overrides the nearest embedts.workspace.json SDK selection.
/// SDK source is read during application compilation, never during the Rust build.
#[derive(Clone, Debug, Default)]
pub struct BuildOptions {
    pub sdk: Option<PathBuf>,
    pub workspace: Option<PathBuf>,
    /// Allowed root for local `rust:` imports. Defaults to the source workspace.
    pub rust_root: Option<PathBuf>,
    pub locked: bool,
    pub offline: bool,
}

/// Deployment support is a property of the installed tools, not of the target ISA or SDK.
pub const TRANSPORTS: &[&str] = &[
    #[cfg(feature = "mosaico-usb")]
    "mosaico-usb-v1",
];

pub fn toolchain_identity() -> serde_json::Value {
    serde_json::json!({
        "name":"embedts", "version":env!("CARGO_PKG_VERSION"),
        "tsrs":TSRS_VERSION, "tsrs_commit":TSRS_COMMIT,
        "typescript":TYPESCRIPT_VERSION, "typescript_commit":TYPESCRIPT_COMMIT,
        "implementation":"rust", "sdk_mode":"external",
        "profile":AppTarget::default().identity(),"transports":TRANSPORTS,
        "static":{"emit":["staticlib","rust"],"c_abi":static_app::ABI}
    })
}

fn typescript(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|s| s.to_str()),
        Some("ts" | "tsx")
    )
}

fn declaration(path: &Path) -> bool {
    path.file_stem()
        .is_some_and(|s| s.to_string_lossy().ends_with(".d"))
}

fn with_workspace<T: Send + 'static>(
    input: &Path,
    options: &BuildOptions,
    delivery: profile::Delivery,
    compile: impl FnOnce(&workspace::Workspace, &Path, &Path) -> Result<T> + Send + 'static,
) -> Result<T> {
    let input = input.canonicalize().map_err(|e| e.to_string())?;
    if !typescript(&input) || declaration(&input) {
        return Err("input must be a .ts or .tsx source file (not a declaration)".into());
    }
    let options = options.clone();
    // Match the upstream tsrs CLI's stack allowance for recursive type checking.
    std::thread::Builder::new()
        .name("embedts".into())
        .stack_size(512 * 1024 * 1024)
        .spawn(move || {
            let workspace = workspace::Workspace::load(&input, &options, delivery)?;
            let temporary = tempfile::Builder::new()
                .prefix("embedts-")
                .tempdir()
                .map_err(|e| e.to_string())?;
            compile(&workspace, &input, temporary.path())
        })
        .map_err(|e| e.to_string())?
        .join()
        .map_err(|_| "TypeScript compiler thread panicked".to_string())?
}

/// Type-check and lower the entry without linking a target image.
pub fn check(input: impl AsRef<Path>) -> Result<String> {
    check_with_options(input, &BuildOptions::default())
}

pub fn check_with_options(input: impl AsRef<Path>, options: &BuildOptions) -> Result<String> {
    Ok(aot::check(
        input.as_ref(),
        options,
        profile::Delivery::Dynamic(AppTarget::default()),
    )?
    .lowered
    .source)
}

pub fn compile(input: impl AsRef<Path>) -> Result<Vec<u8>> {
    compile_with_options(input, &BuildOptions::default())
}

pub fn compile_with_options(input: impl AsRef<Path>, options: &BuildOptions) -> Result<Vec<u8>> {
    let checked = aot::check(
        input.as_ref(),
        options,
        profile::Delivery::Dynamic(AppTarget::default()),
    )?;
    AppTarget::default().link(&checked.lowered, options, TargetInstall::CheckOnly)
}

pub(crate) fn write_package(bytes: &[u8], output: &Path) -> Result<()> {
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    use std::io::Write;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.persist(output).map_err(|e| e.to_string())?;
    Ok(())
}

/// Compile completely before atomically replacing an existing output package.
pub fn build(input: impl AsRef<Path>, output: impl AsRef<Path>) -> Result<usize> {
    build_with_options(input, output, &BuildOptions::default())
}

pub fn build_with_options(
    input: impl AsRef<Path>,
    output: impl AsRef<Path>,
    options: &BuildOptions,
) -> Result<usize> {
    build_with_install(input, output, options, TargetInstall::CheckOnly)
}

pub fn build_with_install(
    input: impl AsRef<Path>,
    output: impl AsRef<Path>,
    options: &BuildOptions,
    install: TargetInstall,
) -> Result<usize> {
    let output = output.as_ref();
    if output
        .extension()
        .is_none_or(|ext| ext != app::NATIVE_APP_EXTENSION)
    {
        return Err("use .etapp for the native build output".into());
    }
    let checked = aot::check(
        input.as_ref(),
        options,
        profile::Delivery::Dynamic(AppTarget::default()),
    )?;
    let bytes = AppTarget::default().link(&checked.lowered, options, install)?;
    write_package(&bytes, output)?;
    Ok(bytes.len())
}

pub use app::{
    build_app, build_app_for_target, build_app_for_target_with_install, build_app_with_options,
};
pub use native::TargetInstall;
pub use profile::AppTarget;
pub use s31::{check_toolchain as check_s31_toolchain, ABI_VERSION as S31_ABI};
pub use static_app::{build_static, StaticEmit, StaticTarget};
#[cfg(feature = "mosaico-usb")]
pub use usb::{monitor, push_app};
