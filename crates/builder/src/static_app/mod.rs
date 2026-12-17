//! Static delivery is independent of the dynamic loader and deployment transport.
mod bindings;
use crate::{
    aot, native, profile::Delivery, services::Services, BuildOptions, Result, TargetInstall,
};
use object::{read::archive::ArchiveFile, Object, ObjectSection, SectionKind};
use serde_json::{json, Value};
use std::{fs, path::Path};

pub(crate) const ABI: u32 = 1;
const MANIFEST: &str = include_str!("module/Cargo.toml.in");
const LOCK: &str = include_str!("module/Cargo.lock.in");
const LIB: &str = include_str!("module/lib.rs");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StaticEmit {
    Staticlib,
    Rust,
    NativeStaticlib,
    NativeRust,
}
pub struct StaticTarget<'a> {
    pub triple: &'a str,
    pub emit: StaticEmit,
    /// Optional service policy, bound to this exact application entry.
    pub launcher: Option<&'a Path>,
    pub install: TargetInstall,
}

fn policy(input: &Path, launcher: Option<&Path>) -> Result<Services> {
    let Some(path) = launcher else {
        return Ok(Services::default());
    };
    let data: Value = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    Delivery::Static.validate(&data)?;
    let entry = crate::app::source_entry(&data)?;
    if path
        .parent()
        .unwrap_or(Path::new("."))
        .join(entry)
        .canonicalize()
        .as_deref()
        .ok()
        != Some(input)
    {
        return Err("static launcher must match the input entry".into());
    }
    Services::parse(&data)
}

fn c_requirements(lowered: &aot::Lowered, services: &Services) -> Result<String> {
    let core = &lowered.services.core;
    if core.contains("json") || core.contains("args") {
        return Err("C ABI v1 has no JSON channel or launch arguments; use --emit rust".into());
    }
    for (key, &version) in services.required.iter().chain(&services.optional) {
        if lowered.services.native.0.contains_key(key) {
            continue;
        }
        if !matches!(key.as_str(), "input.button" | "output.feedback") || version != 1 {
            return Err(format!(
                "C ABI v1 does not support {key} v{version}; use --emit rust"
            ));
        }
    }
    let clock = core.contains("clock");
    let log = core.contains("log");
    let button = services.required.contains_key("input.button");
    let feedback = services.required.contains_key("output.feedback");
    Ok(format!(
        "const ABI: u32 = {ABI};
const NEED_CLOCK: bool = {clock};
const NEED_LOG: bool = {log};
const NEED_BUTTON: bool = {button};
const NEED_FEEDBACK: bool = {feedback};
"
    ))
}

/// Pre-link object bytes, never a claim about the final firmware or peak RAM.
fn sections(archive: &[u8]) -> Result<Value> {
    let mut text = 0;
    let mut ro = 0;
    let mut data = 0;
    let mut bss = 0;
    let mut objects = 0;
    for member in ArchiveFile::parse(archive)
        .map_err(|e| e.to_string())?
        .members()
    {
        let member = member.map_err(|e| e.to_string())?;
        if member.name().starts_with(b"lib.rmeta") {
            continue;
        }
        let file = object::File::parse(member.data(archive).map_err(|e| e.to_string())?)
            .map_err(|e| format!("reading native object: {e}"))?;
        objects += 1;
        for section in file.sections() {
            if matches!(
                section.segment_name(),
                Ok(Some("__LLVM" | "__DWARF" | "__LD"))
            ) {
                continue;
            }
            match section.kind() {
                SectionKind::Text => text += section.size(),
                SectionKind::ReadOnlyData | SectionKind::ReadOnlyString => ro += section.size(),
                SectionKind::Data => data += section.size(),
                SectionKind::UninitializedData => bss += section.size(),
                _ => {}
            }
        }
    }
    if objects == 0 {
        return Err("empty native archive".into());
    }
    Ok(json!({"objects":objects,"text":text,"rodata":ro,"data":data,"bss":bss}))
}

fn report(dir: &Path, name: &str, data: Value) -> Result<()> {
    let text = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
    fs::write(dir.join(name), text + "\n").map_err(|e| e.to_string())
}

/// Stage a complete C bundle or standalone Rust path dependency. Never replace an existing directory.
pub fn build_static(
    input: impl AsRef<Path>,
    output: impl AsRef<Path>,
    options: &BuildOptions,
    target: StaticTarget<'_>,
) -> Result<()> {
    let triple = target.triple;
    if !triple.contains('-')
        || !triple
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphanumeric)
        || !triple
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        || triple.ends_with(".json")
    {
        return Err(
            "static builds require a Rust target triple, not a board profile or target file".into(),
        );
    }
    let output = std::path::absolute(output).map_err(|e| e.to_string())?;
    if output.symlink_metadata().is_ok() {
        return Err(format!("output already exists: {}", output.display()));
    }
    let input = input.as_ref().canonicalize().map_err(|e| e.to_string())?;
    let mut services = policy(&input, target.launcher)?;
    let native = matches!(
        target.emit,
        StaticEmit::NativeStaticlib | StaticEmit::NativeRust
    );
    let checked = aot::check(
        &input,
        options,
        if native {
            Delivery::NativeStatic
        } else {
            Delivery::Static
        },
    )?;
    let lowered = &checked.lowered;
    services.merge(&lowered.services)?;
    let c = matches!(
        target.emit,
        StaticEmit::Staticlib | StaticEmit::NativeStaticlib
    );
    let emit = if c { "staticlib" } else { "rust" };
    let mut lib = String::from(LIB);
    let mut manifest = String::from(MANIFEST);
    let mut requirements;
    let mut files = Vec::new();
    let contracts = &lowered.services.native;
    let bindings = native.then(|| contracts.rust());
    let mut service_header = None;
    if let Some(bindings) = &bindings {
        lib.push_str("\npub mod services;\nuse services::Host as AppHost;\n");
        files.push(("src/services.rs", bindings.as_str()));
    } else {
        lib.push_str("\nuse sdk::Host as AppHost;\n");
    }
    if c {
        requirements = c_requirements(lowered, &services)?;
        if native {
            let (header, adapter) = contracts.c()?;
            service_header = Some(header);
            requirements.push_str("use crate::services::declared as native_supports;\n");
            requirements.push_str(&adapter);
        } else {
            requirements.push_str("fn native_supports(_: &str, _: u16) -> bool { false }\n");
        }
        lib.push_str("\nmod ffi;\n");
        files.push(("src/ffi.rs", include_str!("module/ffi.rs")));
        files.push(("src/requirements.rs", requirements.as_str()));
    } else {
        if !lowered.rust_modules.is_empty() {
            return Err(
                "portable Rust source export cannot bundle local rust: dependencies".into(),
            );
        }
        // Build a real Rust library for the selected target, but export source:
        // final monomorphization, allocator and panic handling belong to the host.
        if native {
            lib.push_str(
                "
fn check_native(host: &impl AppHost, name: &str, version: u16) -> sdk::Result<bool> {
    if !services::declared(name, version) { return Ok(false); }
    services::require(host, name, version)?;
    Ok(true)
}
",
            );
        } else {
            lib.push_str("\nfn check_native(_: &impl AppHost, _: &str, _: u16) -> sdk::Result<bool> { Ok(false) }\n");
        }
        lib.push_str(include_str!("module/rust.rs"));
        // A consumer rebuilding the exported source must get the same lease layout.
        if lowered.scenes {
            manifest = manifest.replace(
                "default = [\"local-capabilities\"]",
                "default = [\"local-capabilities\", \"scene\"]",
            );
        }
        if lowered.services.standard.contains("view.canvas") {
            manifest = manifest.replace("default = [", "default = [\"view-canvas\", ");
        }
        let required: Vec<_> = services.required.iter().collect();
        let optional: Vec<_> = services.optional.iter().collect();
        lib.push_str(&format!(
            "
pub const REQUIRED: &[(&str, u16)] = &{required:?};
pub const OPTIONAL: &[(&str, u16)] = &{optional:?};
"
        ));
        manifest = manifest
            .replace("\"staticlib\"", "\"rlib\"")
            .replace("lto = \"fat\"", "lto = false");
    }
    files.push(("src/lib.rs", lib.as_str()));
    let project = native::Project {
        name: &format!("static-v{ABI}-{emit}"),
        target: triple,
        flags: &[],
        artifact: if !c {
            "libembedts_app.rlib"
        } else if triple.ends_with("msvc") {
            "embedts_app.lib"
        } else {
            "libembedts_app.a"
        },
        lock: LOCK,
        manifest: &manifest,
        files: &files,
    };
    let archive = project.build(lowered, options, target.install)?;
    let parent = output.parent().ok_or("expected a new output directory")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let dir = stage.path();
    let mut capabilities = json!({
        "format":"embedts-static-v1", "compiler":env!("CARGO_PKG_VERSION"), "target":triple, "emit":emit,
        "c_abi": c.then_some(ABI), "core":lowered.services.core,
        "native_services": native,
        "sdk": checked.sdk,
        "requires":services.required, "optional":services.optional,
    });
    if let Some(binding) = service_header.as_ref().or(bindings.as_ref()) {
        // Detect accidental mixing of bundles even when the service versions
        // match. These hashes are consistency checks, not a package signature.
        let contract = contracts.report();
        capabilities["contract_sha256"] =
            json!(crate::app::digest(contract.to_string().as_bytes()));
        capabilities["bindings_sha256"] = json!(crate::app::digest(binding.as_bytes()));
        report(dir, "contract.json", contract)?;
    }
    if let Some(header) = service_header {
        fs::write(dir.join("embedts_services.h"), header).map_err(|e| e.to_string())?;
    }
    if c {
        fs::write(dir.join("libembedts_app.a"), &archive).map_err(|e| e.to_string())?;
        fs::write(
            dir.join("embedts_app.h"),
            include_str!("module/embedts_app.h"),
        )
        .map_err(|e| e.to_string())?;
    } else {
        project.write_sources(dir, &manifest, &lowered.source)?;
        fs::write(dir.join("Cargo.lock"), LOCK).map_err(|e| e.to_string())?;
    }
    report(dir, "capabilities.json", capabilities)?;
    report(
        dir,
        "memory.json",
        json!({
            "target":triple, "archive_kind":if c {"staticlib"}else{"build-time rlib (before host monomorphization)"},
            "archive_bytes":archive.len(),"prelink_section_bytes":sections(&archive)?,
            "heap_required":true,"allocator":if c {"embedts_alloc/free"} else {"host GlobalAlloc"},
            "stack":"caller", "peak_heap_bytes":null, "peak_stack_bytes":null, "linked_flash_bytes":null,
        }),
    )?;
    fs::rename(dir, &output).map_err(|e| e.to_string())?;
    Ok(())
}
