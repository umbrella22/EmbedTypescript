use crate::{
    aot, toolchain_identity, write_package, AppTarget, BuildOptions, Result, TargetInstall,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

// Device registry contract: firmware/os/src/apps/registry::ID_MAX_LEN.
const APP_ID_MAX_BYTES: usize = 63;
pub(crate) const NATIVE_APP_EXTENSION: &str = "etapp";

pub(crate) fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn identity(manifest: &Value) -> Result<&str> {
    let id = manifest["id"].as_str().ok_or("launcher requires an id")?;
    if id.is_empty()
        || id.len() > APP_ID_MAX_BYTES
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!(
            "launcher id must have 1..={APP_ID_MAX_BYTES} ASCII letters, digits, '_' or '-'"
        ));
    }
    Ok(id)
}

// A previous `app --out` can be anywhere under the source. Match both our
// report and its payload, not a user directory name or an arbitrary JSON file.
fn is_app_output(path: &Path) -> bool {
    let report = path.join("build-report.json");
    if !report.symlink_metadata().is_ok_and(|m| m.is_file()) {
        return false;
    }
    let Some(report) = std::fs::File::open(report)
        .ok()
        .and_then(|file| serde_json::from_reader::<_, Value>(std::io::BufReader::new(file)).ok())
    else {
        return false;
    };
    report["toolchain"]["name"] == "embedts"
        && report["target"] == AppTarget::default().name()
        && report["applications"].as_array().is_some_and(|apps| {
            apps.iter().any(|app| {
                identity(app).is_ok_and(|id| {
                    let payload = path.join(id);
                    payload.symlink_metadata().is_ok_and(|m| m.is_dir())
                        && payload.join("launcher.json").is_file()
                })
            })
        })
}

/// Apply the same exclusion to source trees and prebuilt USB payloads.
pub(crate) fn is_source(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["ts", "tsx", "mts", "cts", "etb", "lua", "s31app"]
            .iter()
            .any(|&suffix| ext.eq_ignore_ascii_case(suffix))
    })
}

fn resources(
    source: &Path,
    relative: &Path,
    destination: &Path,
    build_inputs: &[PathBuf],
) -> Result<()> {
    for item in std::fs::read_dir(source.join(relative)).map_err(|e| e.to_string())? {
        let item = item.map_err(|e| e.to_string())?;
        let name = item.file_name();
        let text = name.to_string_lossy();
        if text.starts_with('.') || matches!(text.as_ref(), "node_modules" | "dist") {
            continue;
        }
        let kind = item.file_type().map_err(|e| e.to_string())?;
        if kind.is_symlink() {
            return Err(format!(
                "symbolic application resource: {}",
                item.path().display()
            ));
        }
        let child = relative.join(&name);
        if kind.is_dir() {
            if !build_inputs.contains(&item.path()) && !is_app_output(&item.path()) {
                resources(source, &child, destination, build_inputs)?;
            }
            continue;
        }
        if matches!(
            text.as_ref(),
            "launcher.json"
                | "package.json"
                | "package-lock.json"
                | "pnpm-lock.yaml"
                | "pnpm-workspace.yaml"
                | "yarn.lock"
                | "tsconfig.json"
                | "embedts.workspace.json"
                | "embedts-toolchain.json"
        ) || is_source(&child)
            || child
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(NATIVE_APP_EXTENSION))
        {
            continue;
        }
        let target = destination.join(child);
        std::fs::create_dir_all(target.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::copy(item.path(), target).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Shared entry validation for dynamic packaging and static service policy.
pub(crate) fn source_entry(manifest: &Value) -> Result<PathBuf> {
    let entry = Path::new(
        manifest["entry"]
            .as_str()
            .ok_or("launcher requires an entry")?,
    )
    .to_path_buf();
    if !crate::typescript(&entry)
        || crate::declaration(&entry)
        || entry
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        || entry.as_os_str().is_empty()
    {
        return Err("entry must name a relative .ts or .tsx source".into());
    }
    Ok(entry)
}

/// Assemble one TS application into a new directory, publishing only after success.
/// The launcher ID controls the installed identity independently of the source folder name.
pub fn build_app(source: impl AsRef<Path>, output: impl AsRef<Path>) -> Result<()> {
    build_app_with_options(source, output, &BuildOptions::default())
}

pub fn build_app_with_options(
    source: impl AsRef<Path>,
    output: impl AsRef<Path>,
    options: &BuildOptions,
) -> Result<()> {
    build_app_for_target(source, output, options, AppTarget::default()).map(drop)
}

/// Build the application and return the published directory that contains launcher.json.
pub fn build_app_for_target(
    source: impl AsRef<Path>,
    output: impl AsRef<Path>,
    options: &BuildOptions,
    target: AppTarget,
) -> Result<PathBuf> {
    build_app_for_target_with_install(source, output, options, target, TargetInstall::CheckOnly)
}

/// Build an application with the caller's policy for installing a missing Rust target.
pub fn build_app_for_target_with_install(
    source: impl AsRef<Path>,
    output: impl AsRef<Path>,
    options: &BuildOptions,
    target: AppTarget,
    install: TargetInstall,
) -> Result<PathBuf> {
    let source = source.as_ref().canonicalize().map_err(|e| e.to_string())?;
    let output = std::path::absolute(output).map_err(|e| e.to_string())?;
    if output.exists() {
        return Err(format!("output already exists: {}", output.display()));
    }
    let mut manifest: Value = serde_json::from_slice(
        &std::fs::read(source.join("launcher.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let delivery = crate::profile::Delivery::Dynamic(target);
    delivery.validate(&manifest)?;
    let identity = identity(&manifest)?.to_owned();
    let mut services = crate::services::Services::parse(&manifest)?;
    let entry = source_entry(&manifest)?;
    let parent = output.parent().ok_or("output must name a directory")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let temporary = tempfile::Builder::new()
        .prefix(".embedts-app-")
        .tempdir_in(parent)
        .map_err(|e| e.to_string())?;
    let destination = temporary.path().join(&identity);
    std::fs::create_dir(&destination).map_err(|e| e.to_string())?;
    let checked = aot::check(&source.join(&entry), options, delivery)?;
    // Diagnose a conflicting contract before invoking the target linker or rustup.
    services.merge(&checked.lowered.services)?;
    let bytes = target.link(&checked.lowered, options, install)?;
    if !services.optional.is_empty() {
        manifest["optional"] = json!(services.optional);
    }
    if !services.required.is_empty() {
        manifest["requires"] = json!(services.required);
    }
    resources(&source, Path::new(""), &destination, &checked.build_inputs)?;
    let compiled_entry = entry.with_extension(NATIVE_APP_EXTENSION);
    write_package(&bytes, &destination.join(&compiled_entry))?;
    manifest["entry"] = json!(compiled_entry.to_string_lossy().replace('\\', "/"));
    std::fs::write(
        destination.join("launcher.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
        ),
    )
    .map_err(|e| e.to_string())?;
    let sha256 = digest(&bytes);
    let report = json!({
        "target":target.name(), "toolchain":toolchain_identity(), "sdk":checked.sdk,
        "applications":[{
            "id":identity, "source":source, "entry":manifest["entry"],
            "requires":services.required, "optional":services.optional,
            "bytes":bytes.len(), "sha256":sha256
        }]
    });
    std::fs::write(
        temporary.path().join("build-report.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        ),
    )
    .map_err(|e| e.to_string())?;
    std::fs::rename(temporary.path(), &output).map_err(|e| e.to_string())?;
    Ok(output.join(identity))
}
