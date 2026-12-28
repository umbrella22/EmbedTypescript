use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../..");
    let sdk = root.join("packages/sdk");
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
    let motion = root.join("examples/motion-lab/scripts");
    println!("cargo:rerun-if-changed={}", motion.display());
    println!("cargo:rerun-if-changed=recovery.ts");
    println!("cargo:rerun-if-changed=Counter.tsx");
    for (name, entry) in [
        (
            "system_demo",
            root.join("examples/system-demo/scripts/main.tsx"),
        ),
        ("inline", PathBuf::from("inline.tsx")),
        ("actions", PathBuf::from("actions.tsx")),
        ("reactive", PathBuf::from("reactive.tsx")),
        ("dashboard", PathBuf::from("dashboard/scripts/main.tsx")),
        ("signals", PathBuf::from("signals.tsx")),
        ("stability", PathBuf::from("stability.tsx")),
        ("components", PathBuf::from("components.tsx")),
        ("math_projection", PathBuf::from("math_projection.tsx")),
        ("guard_order", PathBuf::from("guard_order.tsx")),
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
        let mut generated = generated;
        if name == "stability" {
            // Instrument the sole string-valued computation *after* purity analysis.
            let start = "|| -> sdk::Result<&'static str> {";
            assert_eq!(generated.matches(start).count(), 1);
            generated = generated.replace(start, &format!("{start} super::count(\"compute\");"));
        }
        if matches!(
            name,
            "signals" | "stability" | "math_projection" | "components"
        ) {
            // Count actual evaluated nodes in this fixture, not the number of
            // renderer calls. No counters or callbacks are linked on device.
            generated = generated.replace("sdk::view::Node::from_parts(", "super::measured_node(");
        }
        fs::write(out_dir.join(format!("{name}.rs")), generated).unwrap();
    }
}
