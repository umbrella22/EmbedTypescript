use crate::{s31::ABI_VERSION, BuildOptions, Result};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
};

pub(crate) struct Workspace {
    pub root: PathBuf,
    pub sdk_files: Vec<PathBuf>,
    pub sdk: Option<Value>,
    pub modules: BTreeMap<String, PathBuf>,
    pub numeric_declaration: Option<PathBuf>,
    pub rust_modules: BTreeMap<String, RustModule>,
    _assets: tempfile::TempDir,
}

#[derive(Clone)]
pub(crate) struct RustModule {
    pub package: String,
    pub alias: String,
    pub directory: PathBuf,
    pub declarations: PathBuf,
}

fn rust_modules(
    root: &Path,
    rust_root: Option<&Path>,
    config: &Value,
    modules: &mut BTreeMap<String, PathBuf>,
) -> Result<BTreeMap<String, RustModule>> {
    let mut rust_modules = BTreeMap::new();
    let Some(entries) = config.get("rust") else {
        return Ok(rust_modules);
    };
    let entries = entries
        .as_object()
        .ok_or("workspace rust must be an object")?;
    let allowed = rust_root.unwrap_or(root);
    let boundary = if rust_root.is_some() {
        "--rust-root"
    } else {
        "the source workspace (use --rust-root to authorize a shared directory)"
    };
    for (index, (specifier, config)) in entries.iter().enumerate() {
        let package = specifier
            .strip_prefix("rust:")
            .filter(|name| {
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
            })
            .ok_or_else(|| {
                format!("Rust module {specifier:?} must be rust:<Cargo package name>")
            })?;
        let resolve = |key: &str| {
            let relative = config[key]
                .as_str()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| format!("{specifier} requires {key}"))?;
            let path = Path::new(relative);
            if path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_))) {
                return Err(format!(
                    "{specifier} {key} must be relative to its workspace"
                ));
            }
            let resolved = root
                .join(path)
                .canonicalize()
                .map_err(|error| format!("{specifier} {key} {relative:?}: {error}"))?;
            if !resolved.starts_with(allowed) {
                return Err(format!("{specifier} {key} resolves outside {boundary}"));
            }
            Ok(resolved)
        };
        let directory = resolve("path")?;
        let manifest = directory.join("Cargo.toml");
        if !manifest.is_file() {
            return Err(format!("{specifier} path must contain Cargo.toml"));
        }
        let manifest = manifest
            .canonicalize()
            .map_err(|error| format!("{specifier} Cargo.toml: {error}"))?;
        if !manifest.starts_with(allowed) {
            return Err(format!(
                "{specifier} Cargo.toml resolves outside {boundary}"
            ));
        }
        let declarations = resolve("types")?;
        if !declarations.is_file() || !declarations.to_string_lossy().ends_with(".d.ts") {
            return Err(format!("{specifier} types must name a .d.ts file"));
        }
        if modules
            .insert(specifier.clone(), declarations.clone())
            .is_some()
        {
            return Err(format!("duplicate workspace export: {specifier}"));
        }
        rust_modules.insert(
            specifier.clone(),
            RustModule {
                alias: format!("embedts_rust_{index}"),
                package: package.to_owned(),
                directory,
                declarations,
            },
        );
    }
    Ok(rust_modules)
}

fn manifest(directory: &Path) -> Result<Value> {
    let path = directory.join("package.json");
    serde_json::from_slice(&std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn exports(
    directory: &Path,
    manifest: &Value,
    modules: &mut BTreeMap<String, PathBuf>,
) -> Result<()> {
    let name = manifest["name"]
        .as_str()
        .ok_or("source package requires a name")?;
    if let Some(exports) = manifest["exports"].as_object() {
        for (subpath, target) in exports {
            let file = directory
                .join(
                    target
                        .as_str()
                        .ok_or("source exports must name TypeScript files")?,
                )
                .canonicalize()
                .map_err(|e| format!("{name}/{subpath}: {e}"))?;
            if !file.starts_with(directory)
                || file.extension().is_none_or(|ext| ext != "ts")
                || !(subpath == "." || subpath.starts_with("./"))
            {
                return Err(format!(
                    "invalid TypeScript source export: {name}/{subpath}"
                ));
            }
            let specifier = if subpath == "." {
                name.to_string()
            } else {
                format!("{name}{}", &subpath[1..])
            };
            if modules.insert(specifier.clone(), file).is_some() {
                return Err(format!("duplicate workspace export: {specifier}"));
            }
        }
    }
    Ok(())
}

fn sdk_source_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            sdk_source_files(&entry.path(), files)?;
        } else if entry.path().extension().is_some_and(|ext| ext == "ts") {
            files.push(entry.path().canonicalize().map_err(|e| e.to_string())?);
        }
    }
    Ok(())
}

impl Workspace {
    pub fn load(input: &Path, options: &BuildOptions) -> Result<Self> {
        let assets = tempfile::tempdir().map_err(|e| e.to_string())?;
        let root = assets.path().canonicalize().map_err(|e| e.to_string())?;
        std::fs::write(
            root.join("tsconfig.base.json"),
            include_str!("../defaults/tsconfig.json"),
        )
        .map_err(|e| e.to_string())?;
        let workspace = options
            .workspace
            .as_ref()
            .map(|path| {
                path.canonicalize()
                    .map_err(|error| format!("--workspace {}: {error}", path.display()))
            })
            .transpose()?;
        let source_root = workspace.as_deref().or_else(|| {
            input
                .ancestors()
                .find(|p| p.join("embedts.workspace.json").is_file())
        });
        let config: Value = match source_root {
            Some(workspace) => {
                let path = workspace.join("embedts.workspace.json");
                serde_json::from_slice(
                    &std::fs::read(&path)
                        .map_err(|error| format!("{}: {error}", path.display()))?,
                )
                .map_err(|e| format!("{}: {e}", path.display()))?
            }
            None => json!({}),
        };
        if !config.is_object() {
            return Err("workspace configuration must be an object".into());
        }
        let sdk_path = match &options.sdk {
            Some(path) => Some(path.clone()),
            None => match config.get("sdk") {
                Some(value) => Some(
                    source_root.unwrap().join(
                        value
                            .as_str()
                            .ok_or("workspace sdk must be a directory path")?,
                    ),
                ),
                None => None,
            },
        };
        let mut modules = BTreeMap::new();
        let mut sdk = None;
        let mut sdk_files = Vec::new();
        let mut numeric_declaration = None;
        if let Some(path) = sdk_path {
            let directory = path
                .canonicalize()
                .map_err(|e| format!("SDK {}: {e}", path.display()))?;
            let package = manifest(&directory)?;
            if package["name"] != "@dango/sdk" {
                return Err("selected SDK must be the @dango/sdk source package".into());
            }
            let version = package["version"]
                .as_str()
                .filter(|v| !v.is_empty())
                .ok_or("SDK requires a version")?;
            if package["embedts"]["s31"]["abi"].as_u64() != Some(u64::from(ABI_VERSION)) {
                return Err(format!(
                    "SDK S31 ABI mismatch: builder requires {}",
                    ABI_VERSION
                ));
            }
            let api_directory = directory
                .join("src/api")
                .canonicalize()
                .map_err(|e| format!("SDK src/api: {e}"))?;
            if !api_directory.starts_with(&directory) {
                return Err("SDK API directory must stay inside the selected SDK".into());
            }
            exports(&directory, &package, &mut modules)?;
            numeric_declaration = modules.get("@dango/sdk/numeric").cloned();
            let native_file = modules
                .get("@dango/sdk/native")
                .ok_or("SDK requires a ./native declaration export")?
                .clone();
            if !native_file.starts_with(&api_directory)
                || !native_file.to_string_lossy().ends_with(".d.ts")
            {
                return Err("SDK ./native must export a declaration inside src/api".into());
            }
            // SDK source is compiled, including private relative modules in
            // node_modules that tsrs otherwise classifies as external libraries.
            // Every SDK source file must be a depth-zero compilation input.
            sdk_files.extend(modules.values().cloned());
            sdk_source_files(&directory.join("src"), &mut sdk_files)?;
            sdk_files.sort();
            sdk_files.dedup();
            for name in [
                "system",
                "hardware",
                "storage",
                "ui",
                "schema",
                "display",
                "image",
                "thread",
                "brain",
                "default-brain",
            ] {
                if let Some(file) = modules.get(&format!("@dango/sdk/{name}")).cloned() {
                    modules.insert(format!("dango:{name}"), file);
                }
            }
            sdk = Some(json!({"name":"@dango/sdk", "version":version, "s31":{"abi":ABI_VERSION}}));
        }
        if let Some(packages) = config.get("packages") {
            for package in packages
                .as_array()
                .ok_or("workspace packages must be an array")?
            {
                let relative = Path::new(
                    package
                        .as_str()
                        .ok_or("workspace package must be a relative directory")?,
                );
                if relative.is_absolute()
                    || relative
                        .components()
                        .any(|c| !matches!(c, std::path::Component::Normal(_)))
                {
                    return Err("workspace package must stay inside its source workspace".into());
                }
                let workspace = source_root.unwrap();
                let directory = workspace
                    .join(relative)
                    .canonicalize()
                    .map_err(|e| e.to_string())?;
                if !directory.starts_with(workspace) {
                    return Err("workspace package escapes source workspace".into());
                }
                exports(&directory, &manifest(&directory)?, &mut modules)?;
            }
        }
        let rust_root = options
            .rust_root
            .as_ref()
            .map(|path| {
                let root = path
                    .canonicalize()
                    .map_err(|error| format!("--rust-root {}: {error}", path.display()))?;
                if !root.is_dir() {
                    return Err(format!(
                        "--rust-root {} must be a directory",
                        root.display()
                    ));
                }
                Ok(root)
            })
            .transpose()?;
        let rust_modules = rust_modules(
            source_root.unwrap_or(&root),
            rust_root.as_deref(),
            &config,
            &mut modules,
        )?;
        Ok(Self {
            root,
            sdk_files,
            sdk,
            modules,
            numeric_declaration,
            rust_modules,
            _assets: assets,
        })
    }
}
