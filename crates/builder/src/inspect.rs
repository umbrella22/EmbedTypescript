//! Local package inspection only: never execute code, compile or open a port.
use crate::{app, profile::Delivery, s31, services::Services, AppTarget, Result};
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    path::{Component, Path},
};

fn read(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let meta = path
        .symlink_metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(format!(
            "expected a regular file up to {limit} bytes: {}",
            path.display()
        ));
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_end(&mut data))
        .map_err(|e| e.to_string())?;
    if data.len() > limit {
        return Err("input changed during inspection".into());
    }
    Ok(data)
}
fn report(path: &Path) -> Result<Value> {
    serde_json::from_slice(&read(path, 1024 * 1024)?)
        .map_err(|e| format!("{}: {e}", path.display()))
}
fn image(path: &Path) -> Result<Value> {
    let bytes = read(path, s31::MAX_IMAGE)?;
    let mut data = s31::inspect(&bytes)?;
    data["sha256"] = json!(app::digest(&bytes));
    Ok(data)
}

pub fn inspect(path: &Path) -> Result<Value> {
    if !path.is_dir() {
        return image(path);
    }
    if path.join("launcher.json").is_file() {
        let launcher = report(&path.join("launcher.json"))?;
        let id = app::identity(&launcher)?;
        Delivery::Dynamic(AppTarget::S31).validate(&launcher)?;
        let services = Services::parse(&launcher)?;
        let entry = launcher["entry"]
            .as_str()
            .ok_or("launcher requires an entry")?;
        let mut file = path.to_owned();
        for part in Path::new(entry).components() {
            match part {
                Component::Normal(name) => file.push(name),
                Component::CurDir => continue,
                _ => return Err("expected a relative package entry".into()),
            }
            if file.is_symlink() {
                return Err("symbolic package entry".into());
            }
        }
        if !entry.ends_with(".etapp") {
            return Err("inspect a built application, not source".into());
        }
        let mut data = image(&file)?;
        data["app"] = json!({"id":id,"entry":entry,"requires":services.required,"optional":services.optional});
        return Ok(data);
    }
    let caps = report(&path.join("capabilities.json"))?;
    let memory = report(&path.join("memory.json"))?;
    let target = caps["target"]
        .as_str()
        .filter(|x| !x.is_empty())
        .ok_or("missing static target")?;
    if caps["format"] != "embedts-static-v1" || memory["target"] != target {
        return Err("inconsistent static reports".into());
    }
    Services::parse(&caps)?;
    match caps["emit"].as_str() {
        Some("staticlib")
            if caps["c_abi"] == crate::static_app::ABI && path.join("embedts_app.h").is_file() =>
        {
            let archive = path.join("libembedts_app.a");
            let m = archive.symlink_metadata().map_err(|e| e.to_string())?;
            if !m.is_file() || Some(m.len()) != memory["archive_bytes"].as_u64() {
                return Err("static archive size mismatch".into());
            }
            let mut magic = [0; 8];
            fs::File::open(archive)
                .and_then(|mut f| f.read_exact(&mut magic))
                .map_err(|e| e.to_string())?;
            if &magic != b"!<arch>\n" {
                return Err("invalid static archive".into());
            }
        }
        Some("rust") if path.join("Cargo.toml").is_file() && path.join("src/app.rs").is_file() => {}
        _ => return Err("incomplete or unsupported static bundle".into()),
    }
    Ok(json!({"format":"embedts-static-v1","capabilities":caps,"memory":memory}))
}
