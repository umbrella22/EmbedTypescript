use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../..");
    let sdk = root.join("typescript/packages/sdk");
    println!("cargo:rerun-if-changed={}", sdk.display());
    println!(
        "cargo:rerun-if-changed={}",
        root.join("embedts.workspace.json").display()
    );

    let options = embedts_builder::BuildOptions {
        sdk: Some(sdk),
        ..Default::default()
    };
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let motion = root.join("typescript/examples/motion-lab/scripts");
    println!("cargo:rerun-if-changed={}", motion.display());
    println!("cargo:rerun-if-changed=recovery.ts");
    println!("cargo:rerun-if-changed=Counter.tsx");
    for (name, entry) in [
        (
            "system_demo",
            root.join("typescript/examples/system-demo/scripts/main.tsx"),
        ),
        ("inline", PathBuf::from("inline.tsx")),
        ("reactive", PathBuf::from("reactive.tsx")),
        ("dashboard", PathBuf::from("dashboard/scripts/main.tsx")),
        ("signals", PathBuf::from("signals.tsx")),
        ("pulse", PathBuf::from("pulse/scripts/main.tsx")),
        ("page", PathBuf::from("page.tsx")),
        ("leases", PathBuf::from("leases.tsx")),
        ("canvas", PathBuf::from("canvas.ts")),
        ("motion", motion.join("main.tsx")),
        ("device", PathBuf::from("device.ts")),
        ("semantics", PathBuf::from("semantics.ts")),
        ("screen", PathBuf::from("screen.ts")),
    ] {
        println!("cargo:rerun-if-changed={}", entry.display());
        let generated = embedts_builder::check_with_options(&entry, &options)
            .unwrap_or_else(|err| panic!("lower {}: {err}", entry.display()));
        if name == "pulse" {
            let control = out_dir.join("control.tsx");
            let program = fs::read_to_string(&entry).unwrap();
            fs::write(
                &control,
                program.replace("redraw=\"auto\"", "redraw=\"full\""),
            )
            .unwrap();
            let full = embedts_builder::check_with_options(&control, &options).unwrap();
            assert!(generated.contains(".scene(") && !full.contains(".scene("));
            fs::write(out_dir.join("control.rs"), full).unwrap();
        }
        if name == "signals" {
            // Count actual evaluated nodes in this fixture, not the number of
            // renderer calls. No counters or callbacks are linked on device.
            let measured = generated.replace("sdk::view::Node::new(", "super::measured_node(");
            fs::write(out_dir.join("signals.rs"), measured).unwrap();
        } else {
            fs::write(out_dir.join(format!("{name}.rs")), generated).unwrap();
        }
    }
}
