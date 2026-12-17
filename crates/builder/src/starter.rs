//! Start with a project-local SDK snapshot. No package manager, repository
//! checkout or generated machine-specific paths are needed after creation.
use crate::{app, profile::Delivery, with_workspace, AppTarget, BuildOptions, Result};
use serde_json::json;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

fn sdk_root(explicit: Option<&Path>) -> Result<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(explicit) = explicit {
        candidates.push(explicit.to_owned());
    } else {
        if let Ok(binary) = std::env::current_exe() {
            candidates.push(binary.with_file_name("sdk"));
        }
        for dir in std::env::current_dir()
            .map_err(|e| e.to_string())?
            .ancestors()
        {
            candidates.push(dir.join("node_modules/@embedts/sdk"));
            candidates.push(dir.join("packages/sdk"));
        }
    }
    candidates
        .into_iter()
        .find(|p| p.join("package.json").is_file())
        .ok_or_else(|| {
            "cannot find @embedts/sdk; pass --sdk SDK_DIR or install the SDK beside embedts".into()
        })
}

fn copy_sdk(source: &Path, dest: &Path) -> io::Result<()> {
    // Copy only the public SDK contract, licence and its TS source tree.
    // A symlink in a package is never an instruction to include external data.
    fn copy(root: &Path, out: &Path, rel: &Path) -> io::Result<()> {
        let src = root.join(rel);
        let meta = src.symlink_metadata()?;
        if meta.is_symlink() {
            return Err(io::Error::other(format!(
                "symbolic SDK input: {}",
                rel.display()
            )));
        }
        if meta.is_dir() && rel.starts_with("src") {
            fs::create_dir(out.join(rel))?;
            for entry in fs::read_dir(src)? {
                let entry = entry?;
                let name = entry.file_name();
                if name == "node_modules" || name.to_string_lossy().starts_with('.') {
                    continue;
                }
                if entry.file_type()?.is_dir() || crate::typescript(&entry.path()) {
                    copy(root, out, &rel.join(name))?;
                }
            }
        } else if meta.is_file() {
            fs::copy(src, out.join(rel))?;
        } else {
            return Err(io::Error::other("unexpected SDK input"));
        }
        Ok(())
    }
    fs::create_dir_all(dest)?;
    for item in ["package.json", "src", "LICENSE"] {
        copy(source, dest, Path::new(item))?;
    }
    Ok(())
}

pub fn init(path: &Path, id: Option<&str>, template: &str, sdk: Option<&Path>) -> Result<PathBuf> {
    let output = std::path::absolute(path).map_err(|e| e.to_string())?;
    if output.symlink_metadata().is_ok() {
        return Err(format!("output already exists: {}", output.display()));
    }
    let parent = output.parent().ok_or("expected a new project directory")?;
    let id = id
        .or_else(|| output.file_name()?.to_str())
        .ok_or("specify a UTF-8 --id")?;
    let (entry, source) = match template {
        "counter" => ("scripts/main.tsx", include_str!("../templates/counter.tsx")),
        "headless" => ("scripts/main.ts", include_str!("../templates/headless.ts")),
        "extension" => ("scripts/main.ts", include_str!("../templates/extension.ts")),
        "native" => (
            "scripts/main.ts",
            include_str!("../templates/native/main.ts"),
        ),
        _ => return Err("expected --template counter, headless, extension or native".into()),
    };
    let manifest =
        json!({"schema_version":1,"id":id,"display_name":id,"entry":entry,"visible":true});
    app::identity(&manifest)?;
    let sdk = sdk_root(sdk)?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    let root = stage.path();
    let write =
        |key: &str, data: &str| fs::write(root.join(key), data).map_err(|e| format!("{key}: {e}"));
    copy_sdk(&sdk, &root.join(".embedts-src/sdk"))
        .map_err(|e| format!("SDK {}: {e}", sdk.display()))?;
    fs::create_dir(root.join("scripts")).map_err(|e| e.to_string())?;
    let mut editor: serde_json::Value =
        serde_json::from_str(include_str!("../defaults/tsconfig.json"))
            .map_err(|e| e.to_string())?;
    editor["include"] = json!(["scripts/**/*.ts", "scripts/**/*.tsx"]);
    editor["compilerOptions"]["noEmit"] = json!(true);
    let mut workspace = json!({"sdk":".embedts-src/sdk"});
    if template == "extension" {
        fs::create_dir(root.join(".embedts-src/meter")).map_err(|e| e.to_string())?;
        write(
            ".embedts-src/meter/package.json",
            include_str!("../templates/meter.json"),
        )?;
        write(
            ".embedts-src/meter/index.d.ts",
            include_str!("../templates/meter.d.ts"),
        )?;
        workspace["packages"] = json!([".embedts-src/meter"]);
    }
    if template == "native" {
        fs::create_dir(root.join(".embedts-src/room")).map_err(|e| e.to_string())?;
        write(
            ".embedts-src/room/package.json",
            include_str!("../templates/native/package.json"),
        )?;
        write(
            ".embedts-src/room/index.d.ts",
            include_str!("../templates/native/index.d.ts"),
        )?;
        write(
            ".embedts-src/input.json",
            include_str!("../templates/native/input.json"),
        )?;
        write(
            ".embedts-src/host.c",
            include_str!("../templates/native/host.c"),
        )?;
        fs::create_dir_all(root.join(".embedts-src/rust/src")).map_err(|e| e.to_string())?;
        write(
            ".embedts-src/rust/src/main.rs",
            include_str!("../templates/native/host.rs"),
        )?;
        write(
            ".embedts-src/rust/Cargo.toml",
            include_str!("../templates/native/host.toml.in"),
        )?;
        // The host adds just one local package to the exported app's lock.
        write(
            ".embedts-src/rust/Cargo.lock",
            concat!(
                include_str!("static_app/module/Cargo.lock.in"),
                "\n[[package]]\nname = \"room-host\"\nversion = \"0.1.0\"\ndependencies = [\"embedts-app\"]\n"
            ),
        )?;
        write(".embedts-src/rust/.gitignore", "/app/\n/target/\n")?;
        workspace["packages"] = json!([".embedts-src/room"]);
    }
    write("launcher.json", &format!("{manifest:#}\n"))?;
    write("embedts.workspace.json", &format!("{workspace:#}\n"))?;
    write(entry, source)?;
    if template == "counter" {
        write(
            ".embedts-src/input.json",
            "{\"view\":[[0,2,0],[1,2,0],[2,3,0]]}\n",
        )?;
    }
    // The same validated exports drive the editor and the compiler. In
    // particular, a public specifier need not match the declaration filename.
    let project = root.canonicalize().map_err(|e| e.to_string())?;
    editor["compilerOptions"]["paths"] = with_workspace(
        &root.join(entry),
        &BuildOptions::default(),
        Delivery::Dynamic(AppTarget::default()),
        move |workspace, input, temporary| {
            crate::frontend::lower(workspace, input, temporary, None)?;
            let mut paths = json!({});
            for (name, file) in &workspace.modules {
                let relative = file.strip_prefix(&project).map_err(|e| e.to_string())?;
                paths[name] = json!([format!(
                    "./{}",
                    relative.to_string_lossy().replace('\\', "/")
                )]);
            }
            Ok(paths)
        },
    )?;
    write("tsconfig.json", &format!("{editor:#}\n"))?;
    fs::rename(root, &output).map_err(|e| e.to_string())?;
    Ok(output.join(entry))
}
