use crate::{profile::HOST_ABI, BuildOptions, Result};
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
};

pub(crate) struct Workspace {
    pub native_services: bool,
    pub root: PathBuf,
    pub extensions: crate::extensions::Extensions,
    pub package_inputs: Vec<PathBuf>,
    pub sdk_files: Vec<PathBuf>,
    pub sdk: Option<Value>,
    pub modules: BTreeMap<String, PathBuf>,
    // Explicit pure TypeScript library exports, each bounded by its package.
    pub sdk_libraries: BTreeMap<String, PathBuf>,
    pub sdk_capabilities: BTreeMap<SdkCapability, String>,
    pub rust_modules: BTreeMap<String, RustModule>,
    _assets: tempfile::TempDir,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SdkCapability {
    Runtime,
    Surface,
    Game,
    Numeric,
    Host,
    Storage,
    View,
    Device,
}

impl SdkCapability {
    const MANIFEST_KEYS: [(&str, Self); 8] = [
        ("runtime", Self::Runtime),
        ("surface", Self::Surface),
        ("game", Self::Game),
        ("numeric", Self::Numeric),
        ("host", Self::Host),
        ("storage", Self::Storage),
        ("view", Self::View),
        ("device", Self::Device),
    ];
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

pub(crate) fn export_specifier(name: &str, subpath: &str) -> Option<String> {
    if subpath == "." {
        Some(name.to_owned())
    } else {
        subpath
            .strip_prefix("./")
            .map(|subpath| format!("{name}/{subpath}"))
    }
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
            let specifier = export_specifier(name, subpath)
                .ok_or_else(|| format!("invalid TypeScript source export: {name}/{subpath}"))?;
            let file = directory
                .join(
                    target
                        .as_str()
                        .ok_or("source exports must name TypeScript files")?,
                )
                .canonicalize()
                .map_err(|e| format!("{name}/{subpath}: {e}"))?;
            if !file.starts_with(directory) || !crate::typescript(&file) || !file.is_file() {
                return Err(format!(
                    "invalid TypeScript source export: {name}/{subpath}"
                ));
            }
            if modules.insert(specifier.clone(), file).is_some() {
                return Err(format!("duplicate workspace export: {specifier}"));
            }
        }
    }
    Ok(())
}

fn sdk_capabilities(
    entries: &Value,
    name: &str,
    modules: &BTreeMap<String, PathBuf>,
) -> Result<BTreeMap<SdkCapability, String>> {
    let mut capabilities = BTreeMap::new();
    for (key, export) in entries
        .as_object()
        .ok_or("SDK requires an embedts.contract.capabilities object")?
    {
        let &(_, capability) = SdkCapability::MANIFEST_KEYS
            .iter()
            .find(|(name, _)| name == key)
            .ok_or_else(|| format!("unsupported SDK capability {key:?}"))?;
        let (specifier, file) = export
            .as_str()
            .and_then(|export| export_specifier(name, export))
            .and_then(|specifier| modules.get_key_value(&specifier))
            .ok_or_else(|| format!("SDK capability {key:?} must name a package export"))?;
        if matches!(
            capability,
            SdkCapability::Host | SdkCapability::Numeric | SdkCapability::Device
        ) && !file.to_string_lossy().ends_with(".d.ts")
        {
            return Err(format!(
                "SDK intrinsic types require a .d.ts export: {}",
                file.display()
            ));
        }
        capabilities.insert(capability, specifier.clone());
    }
    Ok(capabilities)
}

fn sdk_source_files(directory: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            sdk_source_files(&entry.path(), files)?;
        } else if crate::typescript(&entry.path()) {
            files.push(entry.path().canonicalize().map_err(|e| e.to_string())?);
        }
    }
    Ok(())
}

impl Workspace {
    pub fn load(
        input: &Path,
        options: &BuildOptions,
        delivery: crate::profile::Delivery,
    ) -> Result<Self> {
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
        delivery.validate(&config)?;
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
        let mut capabilities = BTreeMap::new();
        let mut sdk_libraries = BTreeMap::new();
        let mut package_inputs = Vec::new();
        if let Some(path) = sdk_path {
            let directory = path
                .canonicalize()
                .map_err(|e| format!("SDK {}: {e}", path.display()))?;
            package_inputs.push(directory.clone());
            let package = manifest(&directory)?;
            let name = package["name"]
                .as_str()
                .filter(|name| !name.is_empty() && !name.contains(':'))
                .ok_or("SDK requires a package name")?;
            let version = package["version"]
                .as_str()
                .filter(|v| !v.is_empty())
                .ok_or("SDK requires a version")?;
            if package["embedts"]["contract"]["abi"].as_u64() != Some(u64::from(HOST_ABI)) {
                return Err(format!(
                    "SDK host ABI mismatch: builder requires {}",
                    HOST_ABI
                ));
            }
            exports(&directory, &package, &mut modules)?;
            let entries = &package["embedts"]["contract"]["capabilities"];
            capabilities = sdk_capabilities(entries, name, &modules)?;
            if let Some(list) = package["embedts"]["contract"].get("libraries") {
                for subpath in list
                    .as_array()
                    .ok_or("SDK libraries must be an array of exports")?
                {
                    let (specifier, file) = subpath
                        .as_str()
                        .and_then(|path| export_specifier(name, path))
                        .and_then(|specifier| modules.get_key_value(&specifier))
                        .ok_or("SDK library must name a package export")?;
                    if crate::declaration(file)
                        || capabilities.values().any(|s| s == specifier)
                        || sdk_libraries
                            .insert(specifier.clone(), directory.clone())
                            .is_some()
                    {
                        return Err(format!(
                            "SDK library requires a distinct TypeScript source export: {specifier}"
                        ));
                    }
                }
            }
            // SDK source is compiled, including private relative modules in
            // node_modules that tsrs otherwise classifies as external libraries.
            // Every SDK source file must be a depth-zero compilation input.
            sdk_files.extend(modules.values().cloned());
            let sources = package["embedts"].get("sources");
            let source = directory.join(match sources {
                Some(path) => path
                    .as_str()
                    .ok_or("SDK sources must be a directory path")?,
                None => "src",
            });
            if sources.is_some() || source.is_dir() {
                let source = source
                    .canonicalize()
                    .map_err(|e| format!("SDK source directory {}: {e}", source.display()))?;
                if !source.starts_with(&directory) {
                    return Err("SDK source directory must stay inside the selected SDK".into());
                }
                sdk_source_files(&source, &mut sdk_files)?;
            }
            if sdk_files.iter().any(|file| !file.starts_with(&directory)) {
                return Err("SDK source files must stay inside the selected SDK".into());
            }
            sdk_files.sort();
            sdk_files.dedup();
            sdk = Some(json!({
                "name": name,
                "version": version,
                "contract": {"abi": HOST_ABI, "capabilities": entries}
            }));
        }
        let mut extensions = crate::extensions::Extensions::new();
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
                let package = manifest(&directory)?;
                exports(&directory, &package, &mut modules)?;
                crate::extensions::register(&package, &modules, &mut extensions)?;
                if package["embedts"].get("services").is_some() {
                    package_inputs.push(directory);
                }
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
            native_services: matches!(delivery, crate::profile::Delivery::NativeStatic),
            root,
            sdk_files,
            extensions,
            package_inputs,
            sdk,
            modules,
            sdk_libraries,
            sdk_capabilities: capabilities,
            rust_modules,
            _assets: assets,
        })
    }
}
