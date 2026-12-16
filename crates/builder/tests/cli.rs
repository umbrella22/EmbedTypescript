#![cfg(feature = "mosaico-usb")]

use std::{fs, process::Command};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_embedts"))
}

fn assert_native_image(bytes: &[u8]) {
    assert_eq!(&bytes[..8], b"DGTSAOT\0");
    assert_eq!(
        u32::from_le_bytes(bytes[8..12].try_into().unwrap()),
        embedts_builder::S31_ABI
    );
    let initialized = u32::from_le_bytes(bytes[16..20].try_into().unwrap()) as usize;
    let relocs = u32::from_le_bytes(bytes[32..36].try_into().unwrap()) as usize;
    assert_eq!(36 + initialized + 4 * relocs, bytes.len());
}

#[test]
fn push_rejects_abi_3_before_opening_the_port() {
    let app = tempfile::tempdir().unwrap();
    fs::write(
        app.path().join("launcher.json"),
        r#"{"id":"old-ui","entry":"main.etapp"}"#,
    )
    .unwrap();
    let mut image = b"DGTSAOT\0".to_vec();
    image.extend(3u32.to_le_bytes());
    fs::write(app.path().join("main.etapp"), image).unwrap();
    let result = cli()
        .arg("push")
        .arg(app.path())
        .args(["--port", "missing-test-port"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("must be rebuilt for ABI 4"));
}

#[test]
fn failed_build_preserves_package_and_success_creates_parents() {
    let root = tempfile::tempdir().unwrap();
    let input = root.path().join("main.ts");
    let output = root.path().join("existing.etapp");
    fs::write(&input, "export function main():number{return 'invalid';}").unwrap();
    fs::write(&output, b"existing package").unwrap();
    let result = cli()
        .arg("build")
        .arg(&input)
        .arg("--out")
        .arg(&output)
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("not assignable"));
    assert_eq!(fs::read(&output).unwrap(), b"existing package");
    fs::write(&input, "export function main():number{return 42;}").unwrap();
    let nested = root.path().join("new/nested/main.etapp");
    let result = cli()
        .arg("build")
        .arg(&input)
        .arg("--out")
        .arg(&nested)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert_native_image(&fs::read(nested).unwrap());
}

#[test]
fn app_uses_launcher_identity_and_publishes_only_successful_payloads() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("friendly-source-folder");
    fs::create_dir_all(source.join("scripts")).unwrap();
    fs::create_dir_all(source.join("assets")).unwrap();
    fs::write(
        source.join("launcher.json"),
        r#"{"id":"installed-id","entry":"scripts/main.ts"}"#,
    )
    .unwrap();
    fs::write(
        source.join("scripts/main.ts"),
        "export function main():number{return 42;}",
    )
    .unwrap();
    fs::write(source.join("package.json"), "{}").unwrap();
    fs::write(source.join("assets/data.bin"), [0, 255]).unwrap();
    fs::write(source.join("scripts/other.lua"), "wrong language").unwrap();
    fs::write(source.join("scripts/stale.etapp"), "old build").unwrap();
    fs::write(source.join("scripts/stale.s31app"), "old build").unwrap();
    let output = root.path().join("payload");
    let result = cli()
        .arg("app")
        .arg(&source)
        .arg("--out")
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let app = output.join("installed-id");
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(app.join("launcher.json")).unwrap()).unwrap();
    assert_eq!(manifest["entry"], "scripts/main.etapp");
    assert_native_image(&fs::read(app.join("scripts/main.etapp")).unwrap());
    assert_eq!(fs::read(app.join("assets/data.bin")).unwrap(), [0, 255]);
    for file in [
        "scripts/main.ts",
        "package.json",
        "scripts/other.lua",
        "scripts/stale.etapp",
        "scripts/stale.s31app",
    ] {
        assert!(!app.join(file).exists());
    }
    let existing = cli()
        .arg("app")
        .arg(&source)
        .arg("--out")
        .arg(&output)
        .output()
        .unwrap();
    assert!(!existing.status.success());
    fs::write(
        source.join("scripts/main.ts"),
        "export function main():number{return 'bad';}",
    )
    .unwrap();
    let failed_output = root.path().join("failed");
    let failed = cli()
        .arg("app")
        .arg(&source)
        .arg("--out")
        .arg(&failed_output)
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert!(!failed_output.exists());
}

#[test]
fn app_excludes_prior_custom_outputs_but_keeps_user_reports() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path();
    fs::write(
        source.join("launcher.json"),
        r#"{"id":"probe","entry":"main.ts"}"#,
    )
    .unwrap();
    fs::write(
        source.join("main.ts"),
        "export function main():number{return 1;}",
    )
    .unwrap();
    fs::create_dir(source.join("assets")).unwrap();
    fs::write(
        source.join("assets/build-report.json"),
        r#"{"target":"s31"}"#,
    )
    .unwrap();
    for (out, contents) in [("build/out1", "old"), ("out2", "new")] {
        fs::write(source.join("assets/banner.txt"), contents).unwrap();
        let result = cli()
            .current_dir(source)
            .args(["app", ".", "--out", out])
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(source.join(out).join("build-report.json").is_file());
        let payload = source.join(out).join("probe");
        assert_eq!(
            fs::read_to_string(payload.join("assets/banner.txt")).unwrap(),
            contents
        );
        assert!(payload.join("assets/build-report.json").is_file());
        assert!(!payload.join("build/out1").exists());
    }
}

#[test]
fn copied_native_cli_checks_pure_ts_with_an_empty_path() {
    let root = tempfile::tempdir().unwrap();
    let binary = root.path().join("embedts");
    fs::copy(env!("CARGO_BIN_EXE_embedts"), &binary).unwrap();
    fs::write(
        root.path().join("main.ts"),
        "export function main():number{return 42;}",
    )
    .unwrap();
    let result = Command::new(&binary)
        .current_dir(root.path())
        .env("PATH", "")
        .args(["check", "main.ts"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}

#[test]
fn s31_diagnostics_precede_cargo_and_leave_no_package() {
    let root = tempfile::tempdir().unwrap();
    let source = root.path().join("source");
    fs::create_dir(&source).unwrap();
    fs::write(
        source.join("launcher.json"),
        r#"{"id":"probe","entry":"main.ts"}"#,
    )
    .unwrap();
    fs::write(
        source.join("main.ts"),
        "export function main(): void {\n  switch (0) { case 0: break; }\n}",
    )
    .unwrap();
    let out = root.path().join("output");
    let rejected = cli()
        .env("PATH", "")
        .args(["app", source.to_str().unwrap(), "--target", "s31", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    let diagnostic = String::from_utf8_lossy(&rejected.stderr);
    assert!(
        diagnostic.contains("main.ts:2:3: EmbedTS AOT unsupported statement SwitchStatement"),
        "{diagnostic}"
    );
    assert!(!out.exists());
}

#[cfg(unix)]
#[test]
fn doctor_only_installs_missing_libraries_after_explicit_opt_in() {
    use std::os::unix::fs::PermissionsExt;

    let root = tempfile::tempdir().unwrap();
    let bin = root.path().join("bin");
    let cargo_home = root.path().join("cargo");
    let libdir = root.path().join("target libs");
    fs::create_dir(&bin).unwrap();
    fs::create_dir(&libdir).unwrap();
    for (name, script) in [
        (
            "cargo",
            r#"#!/bin/sh
set -eu
[ . -ef "$CARGO_HOME/embedts/s31-abi4" ]
[ "$1" = rustc ]
printf '%s\n' "$EMBEDTS_TEST_LIBDIR"
"#,
        ),
        (
            "rustup",
            r#"#!/bin/sh
set -eu
[ . -ef "$CARGO_HOME/embedts/s31-abi4" ]
case "$*" in
    "toolchain list") printf 'test-default (active, default)\ntest-toolchain\n' ;;
    "run test-default rustc --target riscv32imafc-unknown-none-elf --print=target-libdir")
        printf '/other/toolchain/lib\n' ;;
    "run test-toolchain rustc --target riscv32imafc-unknown-none-elf --print=target-libdir")
        printf '%s\n' "$EMBEDTS_TEST_LIBDIR" ;;
    "target list --toolchain test-toolchain") printf 'riscv32imafc-unknown-none-elf\n' ;;
    "target add --toolchain test-toolchain riscv32imafc-unknown-none-elf")
        : > "$EMBEDTS_TEST_LIBDIR/libcore-installed.rlib"
        : > "$EMBEDTS_TEST_LIBDIR/liballoc-installed.rlib"
        : > "$EMBEDTS_TEST_LIBDIR/libcompiler_builtins-installed.rlib" ;;
    *) exit 1 ;;
esac
"#,
        ),
    ] {
        let executable = bin.join(name);
        fs::write(&executable, script).unwrap();
        fs::set_permissions(&executable, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let doctor = || {
        let mut command = cli();
        command
            .env("PATH", &bin)
            .env("CARGO_HOME", &cargo_home)
            .env("EMBEDTS_TEST_LIBDIR", &libdir)
            .args(["doctor", "--target", "s31"]);
        command
    };
    let missing = doctor().output().unwrap();
    assert!(!missing.status.success());
    let message = String::from_utf8_lossy(&missing.stderr);
    assert!(
        message
            .contains("rustup target add --toolchain test-toolchain riscv32imafc-unknown-none-elf"),
        "{message}"
    );
    assert!(!libdir.join("libcore-installed.rlib").exists());

    let installed = doctor().arg("--install-target").output().unwrap();
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    assert!(libdir.join("liballoc-installed.rlib").is_file());
    assert!(String::from_utf8_lossy(&installed.stdout).contains("S31 Rust target ready"));

    // The libraries alone suffice, even when the active compiler has no Rustup.
    fs::remove_file(bin.join("rustup")).unwrap();
    assert!(doctor().output().unwrap().status.success());
}

#[test]
fn invalid_services_are_rejected_before_build_or_usb_access() {
    let source = tempfile::tempdir().unwrap();
    fs::write(
        source.path().join("launcher.json"),
        r#"{"id":"example","entry":"absent.ts","requires":{"sensor.motion":0}}"#,
    )
    .unwrap();
    let out = source.path().join("dist");
    for result in [
        cli()
            .arg("app")
            .arg(source.path())
            .arg("--out")
            .arg(&out)
            .output()
            .unwrap(),
        cli()
            .arg("push")
            .arg(source.path())
            .args(["--port", "invalid-port"])
            .output()
            .unwrap(),
    ] {
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr)
            .contains("invalid requires version for sensor.motion"));
    }
    assert!(!out.exists());
}

#[test]
fn push_rejects_nested_source_before_opening_the_port() {
    let app = tempfile::tempdir().unwrap();
    fs::create_dir(app.path().join("assets")).unwrap();
    fs::write(app.path().join("assets/Panel.TSX"), "private").unwrap();
    let result = cli()
        .arg("push")
        .arg(app.path())
        .args(["--port", "missing-test-port"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr)
        .contains("assets/Panel.TSX: source or retired format"));
}

#[test]
fn target_and_transport_mismatch_precede_files_and_serial_access() {
    let id = cli().arg("--version").output().unwrap();
    let id: serde_json::Value = serde_json::from_slice(&id.stdout).unwrap();
    assert_eq!(id["profile"]["id"], "s31");
    assert_eq!(id["profile"]["delivery"], "etapp");
    assert_eq!(id["transports"][0], "mosaico-usb-v1");
    assert!(id["profile"].get("transport").is_none());
    let app = tempfile::tempdir().unwrap();
    fs::write(
        app.path().join("launcher.json"),
        r#"{"profile":"unknown","id":"wrong-target","entry":"missing.ts"}"#,
    )
    .unwrap();
    let mismatch = cli()
        .arg("app")
        .arg(app.path())
        .arg("--out")
        .arg(app.path().join("output"))
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&mismatch.stderr).contains("profile mismatch"));
    for (name, reason) in [
        ("unknown", "unknown transport"),
        ("mosaico-usb-v1", "profile mismatch"),
    ] {
        let error = cli()
            .arg("push")
            .arg(app.path())
            .args(["--port", "no-device", "--transport", name])
            .output()
            .unwrap();
        assert!(!error.status.success());
        assert!(String::from_utf8_lossy(&error.stderr).contains(reason));
    }
}
