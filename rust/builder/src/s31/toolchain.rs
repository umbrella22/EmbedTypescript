use super::{cargo_command, write_if_changed, ABI_VERSION, RUST_TARGET};
use crate::Result;
use std::{
    fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::Command,
};

/// How to handle a missing Rust target when building an S31 application.
#[derive(Clone, Copy, Debug)]
pub enum TargetInstall {
    CheckOnly,
    Prompt,
    Install,
}

const PROBE_MANIFEST: &str = "\
[workspace]
[package]
name = \"embedts-target-probe\"
version = \"0.0.0\"
edition = \"2024\"
[lib]
path = \"probe.rs\"
";

fn target_libdir(cache: &Path) -> Result<PathBuf> {
    fs::create_dir_all(cache).map_err(|e| e.to_string())?;
    let probe = cache.with_file_name(format!("s31-abi{ABI_VERSION}-probe"));
    fs::create_dir_all(&probe).map_err(|e| e.to_string())?;
    write_if_changed(&probe.join("Cargo.toml"), PROBE_MANIFEST).map_err(|e| e.to_string())?;
    write_if_changed(&probe.join("probe.rs"), "#![no_std]\n").map_err(|e| e.to_string())?;

    // Ask the compiler Cargo actually configured for this target. A
    // dependency-free crate keeps the probe usable before the first fetch.
    let result = cargo_command(cache)
        .args([
            "rustc",
            "--quiet",
            "--offline",
            "--release",
            "--target",
            RUST_TARGET,
        ])
        .arg("--manifest-path")
        .arg(probe.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(probe.join("target"))
        .args(["--", "--print=target-libdir"])
        .output()
        .map_err(|e| {
            format!(
                "could not run Cargo: {e}; install Rust and Cargo and make them available on PATH"
            )
        })?;
    if !result.status.success() {
        return Err(format!(
            "could not query Cargo's Rust compiler for {RUST_TARGET}:\n{}",
            String::from_utf8_lossy(&result.stderr).trim()
        ));
    }
    parse_libdir(&result.stdout)
        .ok_or("Cargo's Rust compiler did not report a target library path".into())
}

fn parse_libdir(output: &[u8]) -> Option<PathBuf> {
    let path = Path::new(
        std::str::from_utf8(output)
            .ok()?
            .trim_end_matches(['\r', '\n']),
    );
    path.is_absolute().then(|| path.to_path_buf())
}

fn has_target_libs(libdir: &Path) -> Result<bool> {
    let entries = match fs::read_dir(libdir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("could not inspect {}: {e}", libdir.display())),
    };
    let mut core = false;
    let mut alloc = false;
    let mut builtins = false;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let Some(stem) = name.to_str().and_then(|name| name.strip_suffix(".rlib")) else {
            continue;
        };
        if entry.path().is_file() {
            core |= stem.starts_with("libcore-");
            alloc |= stem.starts_with("liballoc-");
            builtins |= stem.starts_with("libcompiler_builtins-");
        }
    }
    Ok(core && alloc && builtins)
}

fn rustup(cache: &Path) -> Command {
    let mut rustup = Command::new("rustup");
    rustup.current_dir(cache).env("RUSTUP_AUTO_INSTALL", "0");
    rustup
}

fn matching_rustup_toolchain(cache: &Path, libdir: &Path) -> Option<String> {
    let installed = rustup(cache).args(["toolchain", "list"]).output().ok()?;
    if !installed.status.success() {
        return None;
    }
    let stdout = String::from_utf8(installed.stdout).ok()?;
    // Cargo can use another installed toolchain through RUSTC or its config.
    for toolchain in stdout
        .lines()
        .filter_map(|line| line.split_whitespace().next())
    {
        let result = rustup(cache)
            .args([
                "run",
                toolchain,
                "rustc",
                "--target",
                RUST_TARGET,
                "--print=target-libdir",
            ])
            .output()
            .ok()?;
        if result.status.success() && parse_libdir(&result.stdout).as_deref() == Some(libdir) {
            let targets = rustup(cache)
                .args(["target", "list", "--toolchain", toolchain])
                .output()
                .ok()?;
            if targets.status.success()
                && String::from_utf8_lossy(&targets.stdout)
                    .lines()
                    .any(|line| line.split_whitespace().next() == Some(RUST_TARGET))
            {
                return Some(toolchain.to_owned());
            }
        }
    }
    None
}

fn confirm_install(toolchain: &str) -> Result<bool> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Ok(false);
    }
    eprint!("Rust target {RUST_TARGET} is missing from {toolchain}. Install with rustup? [y/N] ");
    io::stderr().flush().map_err(|e| e.to_string())?;
    let mut answer = String::new();
    io::stdin()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    Ok(matches!(
        answer.trim().to_ascii_lowercase().as_str(),
        "y" | "yes"
    ))
}

pub(super) fn ensure_target(cache: &Path, install: TargetInstall) -> Result<PathBuf> {
    let libdir = target_libdir(cache)?;
    if has_target_libs(&libdir)? {
        return Ok(libdir);
    }
    let toolchain = matching_rustup_toolchain(cache, &libdir).ok_or_else(|| {
        format!(
            "Rust target {RUST_TARGET} is missing from Cargo's compiler ({}); install its target libraries or select a Rustup toolchain",
            libdir.display()
        )
    })?;
    let args = ["target", "add", "--toolchain", &toolchain, RUST_TARGET];
    let command = args.join(" ");
    if !(matches!(install, TargetInstall::Install)
        || matches!(install, TargetInstall::Prompt) && confirm_install(&toolchain)?)
    {
        return Err(format!(
            "Rust target {RUST_TARGET} is missing from {toolchain}; run `rustup {command}` or retry with --install-target"
        ));
    }

    let status = rustup(cache)
        .args(args)
        .status()
        .map_err(|e| format!("could not run rustup {command}: {e}"))?;
    if !status.success() {
        return Err(format!("rustup {command} failed ({status})"));
    }
    let libdir = target_libdir(cache)?;
    if !has_target_libs(&libdir)? {
        return Err(format!(
            "Rust target {RUST_TARGET} is still incomplete in {}; repair it with `rustup target remove --toolchain {toolchain} {RUST_TARGET}`, then `rustup {command}`",
            libdir.display()
        ));
    }
    Ok(libdir)
}
