use serde_json::{json, Value};
use std::{fs, process::Command};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_embedts"))
}
fn image() -> Vec<u8> {
    let mut file = b"DGTSAOT\0".to_vec();
    for v in [
        embedts_builder::S31_ABI,
        0,
        12,
        16,
        0,
        4,
        2,
        0x8067,
        0,
        16,
        4,
        8,
    ] {
        file.extend(v.to_le_bytes());
    }
    file
}

#[test]
fn inspect_validates_layout_relocations_and_services_without_device() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let path = dir.join("main.etapp");
    let launcher = dir.join("launcher.json");
    let file = image();
    fs::write(&path, &file).unwrap();
    fs::write(
        &launcher,
        json!({"id":"test", "requires":{"view":1},"entry":"main.etapp"}).to_string(),
    )
    .unwrap();
    let result = cli().arg("inspect").arg(dir).output().unwrap();
    assert!(result.status.success());
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["loaded_bytes"], 16);
    assert_eq!(report["zero_fill_bytes"], 4);
    assert_eq!(report["relocations"], 2);
    assert_eq!(report["app"]["requires"]["view"], 1);
    assert!(embedts_builder::inspect(&path)
        .unwrap()
        .get("app")
        .is_none());
    for len in [0, 8, 12, 35, 36, 48, file.len() - 1] {
        fs::write(&path, &file[..len]).unwrap();
        assert!(embedts_builder::inspect(dir).is_err());
    }
    for (offset, value) in [
        (0, 0u32),
        (8, 3),
        (12, 1),
        (16, 2),
        (20, 262145),
        (24, 1),
        (28, 13),
        (32, u32::MAX),
        (44, 17),
        (48, 0),
        (48, 3),
        (48, u32::MAX),
        (52, 4),
    ] {
        let mut corrupt = file.clone();
        corrupt[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        fs::write(&path, corrupt).unwrap();
        assert!(embedts_builder::inspect(dir).is_err(), "offset={offset}");
    }
    fs::write(&path, &file).unwrap();
    fs::write(&launcher, r#"{"id":"test","entry":"../main.etapp"}"#).unwrap();
    assert!(embedts_builder::inspect(dir)
        .unwrap_err()
        .contains("relative"));
    fs::write(
        &launcher,
        r#"{"id":"test","entry":"main.etapp","requires":{"view":1},"optional":{"view":2}}"#,
    )
    .unwrap();
    assert!(embedts_builder::inspect(dir).is_err());
}

#[test]
fn init_is_non_destructive_and_failure_is_not_published() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let file = root.join("existing");
    fs::write(&file, "unchanged").unwrap();
    assert!(embedts_builder::init(root, Some("ok"), "headless", None).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "unchanged");
    let new = root.join("project");
    for args in [
        ["--template", "unknown"],
        ["--id", "bad id"],
        ["--sdk", "missing"],
    ] {
        assert!(!cli()
            .current_dir(root)
            .arg("init")
            .arg(&new)
            .args(args)
            .output()
            .unwrap()
            .status
            .success());
        assert!(!new.exists());
    }
    fs::write(root.join("package.json"), "{}").unwrap();
    fs::write(root.join("LICENSE"), "fixture").unwrap();
    fs::create_dir(root.join("src")).unwrap();
    assert!(embedts_builder::init(&new, None, "counter", Some(root)).is_err());
    assert!(!new.exists());
}

#[test]
fn monitor_rejects_deployment_options_and_zero_deadline() {
    for option in [
        vec!["--run"],
        vec!["--follow"],
        vec!["--seconds", "0"],
        vec!["--seconds", "-1"],
        vec!["--transport", "bad"],
    ] {
        let output = cli()
            .args(["monitor", "--port", "missing"])
            .args(option)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("could not open"));
    }
}
