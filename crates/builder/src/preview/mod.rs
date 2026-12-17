//! Build the same lowered program for a desktop host, not a simulated S31.
//! The HTML viewer consumes data only. It never interprets application code.
use crate::{aot, native, profile::Delivery, BuildOptions, Result, TargetInstall};
use std::{
    fs,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

pub struct Preview<'a> {
    pub width: u16,
    pub height: u16,
    pub steps: u32,
    pub input: Option<&'a Path>,
}

pub fn preview(
    entry: &Path,
    output: &Path,
    options: &BuildOptions,
    config: Preview<'_>,
) -> Result<()> {
    if !(1..=1024).contains(&config.width)
        || !(1..=1024).contains(&config.height)
        || !(1..=4096).contains(&config.steps)
    {
        return Err("expected --size 1..1024x1..1024 and --steps 1..4096".into());
    }
    let output = std::path::absolute(output).map_err(|e| e.to_string())?;
    if output.symlink_metadata().is_ok() {
        return Err(format!("output already exists: {}", output.display()));
    }
    let app = prepare(entry, options, config.input)?;
    let run = &app.dir;
    let mut child = Command::new(&app.path)
        .current_dir(run.path())
        .args([
            config.width.to_string(),
            config.height.to_string(),
            config.steps.to_string(),
        ])
        .spawn()
        .map_err(|e| format!("preview: {e}"))?;
    // A program that spins without yielding cannot be stopped by a poll limit.
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            if !status.success() {
                return Err(format!("desktop program stopped: {status}"));
            }
            break;
        }
        if started.elapsed() > Duration::from_secs(15) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("desktop program exceeded 15 s; check for a loop without await".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let trace = fs::read_to_string(run.path().join("trace.json")).map_err(|e| e.to_string())?;
    // Prevent user-controlled strings in the trace from closing the data tag.
    let html = include_str!("viewer.html").replace("__TRACE__", &trace.replace('<', "\\u003c"));
    let parent = output
        .parent()
        .ok_or("expected a preview output directory")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    let stage = tempfile::tempdir_in(parent).map_err(|e| e.to_string())?;
    fs::write(stage.path().join("trace.json"), trace).map_err(|e| e.to_string())?;
    fs::write(stage.path().join("index.html"), html).map_err(|e| e.to_string())?;
    fs::rename(stage.path(), &output).map_err(|e| e.to_string())?;
    Ok(())
}

struct Program {
    dir: tempfile::TempDir,
    path: std::path::PathBuf,
    #[cfg(feature = "scope")]
    sources: Vec<std::path::PathBuf>,
    #[cfg(feature = "scope")]
    interactive: bool,
    #[cfg(feature = "scope")]
    needs_display: bool,
}

fn prepare(entry: &Path, options: &BuildOptions, fixture: Option<&Path>) -> Result<Program> {
    let input = match fixture {
        Some(path) => {
            if fs::metadata(path).map_err(|e| e.to_string())?.len() > 1024 * 1024 {
                return Err("preview input exceeds 1 MiB".into());
            }
            fs::read_to_string(path).map_err(|e| e.to_string())?
        }
        None => "{}".to_owned(),
    };
    let checked = aot::check(entry, options, Delivery::Preview)?;
    if !checked.lowered.rust_modules.is_empty() {
        return Err("dev does not run rust: imports".into());
    }
    let version = Command::new("rustc")
        .arg("-vV")
        .output()
        .map_err(|e| format!("rustc: {e}"))?;
    let info = String::from_utf8_lossy(&version.stdout);
    let triple = info
        .lines()
        .find_map(|line| line.strip_prefix("host: "))
        .ok_or("cannot determine Rust host triple")?;
    let binary = format!("embedts-app{}", std::env::consts::EXE_SUFFIX);
    let declared: std::collections::BTreeMap<_, _> = checked
        .lowered
        .services
        .extensions
        .iter()
        .map(|(name, op)| (name, op.version))
        .collect();
    let declared = serde_json::to_string(&declared).map_err(|e| e.to_string())?;
    // Keep the redistributable font in the CLI, never in an app image.
    let font = format!(
        "pub const DATA: &[u8] = &{:?};",
        include_bytes!("ascii.bin").as_slice()
    );
    let project = native::Project {
        name: "preview-v1",
        target: triple,
        artifact: &binary,
        flags: &[],
        manifest: include_str!("Cargo.toml.in"),
        lock: include_str!("../static_app/module/Cargo.lock.in"),
        files: &[
            ("src/main.rs", include_str!("host.rs")),
            ("src/services.rs", include_str!("services.rs")),
            ("src/declared.json", &declared),
            ("src/font.rs", &font),
            ("src/touch.rs", include_str!("touch.rs")),
            ("src/memory.rs", include_str!("memory.rs")),
            ("src/raster.rs", include_str!("raster.rs")),
            ("src/pipe.rs", include_str!("pipe.rs")),
            ("src/surface.rs", include_str!("surface.rs")),
        ],
    };
    let program = project.build(&checked.lowered, options, TargetInstall::CheckOnly)?;
    let run = tempfile::tempdir().map_err(|e| e.to_string())?;
    let path = run.path().join(binary);
    fs::write(&path, program).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    }
    fs::write(run.path().join("input.json"), input).map_err(|e| e.to_string())?;
    Ok(Program {
        dir: run,
        path,
        #[cfg(feature = "scope")]
        needs_display: checked
            .lowered
            .services
            .standard
            .iter()
            .any(|s| matches!(s.as_str(), "display" | "view")),
        #[cfg(feature = "scope")]
        interactive: checked
            .lowered
            .services
            .standard
            .iter()
            .any(|s| matches!(s.as_str(), "input.wait" | "sensor.motion")),
        #[cfg(feature = "scope")]
        sources: checked
            .build_inputs
            .into_iter()
            .filter(|p| p.is_file())
            .collect(),
    })
}

#[cfg(feature = "scope")]
mod pipe;
#[cfg(feature = "scope")]
pub mod scope;
#[cfg(feature = "scope")]
mod touch;
