use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../..");
    let entry = root.join("typescript/examples/system-demo/scripts/main.ts");
    let sdk = root.join("typescript/packages/sdk");
    println!("cargo:rerun-if-changed={}", entry.display());
    println!("cargo:rerun-if-changed={}", sdk.display());
    println!(
        "cargo:rerun-if-changed={}",
        root.join("embedts.workspace.json").display()
    );

    let generated = embedts_builder::check_with_options(
        entry,
        &embedts_builder::BuildOptions {
            sdk: Some(sdk),
            ..Default::default()
        },
    )
    .expect("lower system-demo with the real SDK");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out_dir.join("system_demo.rs"), generated).unwrap();
}
