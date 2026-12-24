use std::{env, fs, path::PathBuf};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for path in [
        "meter",
        "embedts.workspace.json",
        "../../../packages/sdk",
        "../../../embedts.workspace.json",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    for (name, source) in [
        ("headless", "../../../examples/headless/scripts/main.ts"),
        ("extension", "extension.ts"),
        ("outcome", "outcome.ts"),
        ("telemetry", "telemetry.ts"),
        ("templates", "templates.ts"),
        ("integers", "integers.ts"),
        ("bounds", "bounds.ts"),
        ("cleanup", "cleanup.ts"),
    ] {
        println!("cargo:rerun-if-changed={source}");
        let generated = embedts_builder::check(source).expect("type-check and lower application");
        fs::write(out.join(format!("{name}.rs")), generated).unwrap();
    }
}
