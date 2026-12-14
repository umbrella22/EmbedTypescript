use embedts_builder::{
    build_app_with_options, build_with_options, check, check_with_options, BuildOptions, S31_ABI,
};
use serde_json::json;
use std::{fs, path::Path};

fn sdk(root: &Path, abi: u32) -> BuildOptions {
    let directory = root.join("SDK 空 格");
    fs::create_dir_all(directory.join("src/api")).unwrap();
    fs::write(
        directory.join("package.json"),
        json!({
            "name":"@embedts/sdk", "version":"1.2.3",
            "embedts":{"contract":{"abi":abi,"capabilities":{
                "runtime":"./system", "host":"./native", "game":"./game"
            }}},
            "exports":{
                "./system":"./src/api/system.ts",
                "./native":"./src/api/native.d.ts",
                "./game":"./src/api/game.d.ts"
            }
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        directory.join("src/api/native.d.ts"),
        "export function emit(value:number):void;",
    )
    .unwrap();
    fs::write(
        directory.join("src/api/system.ts"),
        "export function nowMs():number{return 7;}",
    )
    .unwrap();
    fs::write(
        directory.join("src/api/game.d.ts"),
        "export declare function at<T>(values: T[], index: number): T;",
    )
    .unwrap();
    BuildOptions {
        sdk: Some(directory),
        ..Default::default()
    }
}

#[test]
fn reads_borrow_immutable_values_and_keep_reassigned_array_arguments() {
    let root = tempfile::tempdir().unwrap();
    let options = sdk(root.path(), S31_ABI);
    let entry = root.path().join("main.ts");
    fs::write(
        &entry,
        r#"
        import { at } from "@embedts/sdk/game";
        export function main(): number {
            let values = [40];
            const fixed = [2];
            const previous = at(values, (values = [99]).length - 1);
            const result = { value: previous + at(fixed, 0), label: "answer" };
            return result.label === "answer" ? result.value : 0;
        }
        "#,
    )
    .unwrap();
    let lowered = check_with_options(entry, &options).unwrap();
    assert!(lowered.lines().any(|line| {
        line.contains(".borrow().clone(); value }; sdk::at(&array, ") && line.contains(".replace(")
    }));
    assert!(lowered
        .lines()
        .any(|line| line.contains("sdk::at(&v") && line.contains("_fixed, 0.0_f64)")));
    assert!(lowered.contains("_result.f_label.clone()"));
    assert!(lowered.contains("_result.f_value"));
}

#[test]
fn explicit_sdk_overrides_project_and_is_read_on_every_check() {
    let root = tempfile::tempdir().unwrap();
    let options = sdk(root.path(), S31_ABI);
    let entry = root.path().join("main.ts");
    fs::write(
        &entry,
        "import {nowMs} from '@embedts/sdk/system';export function main():number{return nowMs();}",
    )
    .unwrap();
    fs::write(
        root.path().join("embedts.workspace.json"),
        r#"{"sdk":"missing-sdk"}"#,
    )
    .unwrap();
    assert!(check_with_options(&entry, &options)
        .unwrap()
        .contains("sdk.now_ms()"));
    fs::write(
        options.sdk.as_ref().unwrap().join("src/api/system.ts"),
        "export function nowMs():string{return 'changed';}",
    )
    .unwrap();
    assert!(check_with_options(&entry, &options)
        .unwrap_err()
        .contains("not assignable"));
}

#[test]
fn capabilities_select_imports_from_a_renamed_sdk_and_arbitrary_exports() {
    let root = tempfile::tempdir().unwrap();
    let directory = root.path().join("sdk");
    fs::create_dir_all(directory.join("contracts")).unwrap();
    let package = directory.join("package.json");
    let mut manifest = json!({
            "name":"@acme/embedded", "version":"0.1.0",
            "exports":{
                "./clock":"./contracts/core.d.ts",
                "./numbers":"./contracts/scalars.d.ts",
                "./native":"./contracts/host.d.ts",
                "./unrelated":"./contracts/other.d.ts"
            },
            "embedts":{
                "sources":"contracts",
                "contract":{"abi":S31_ABI,"capabilities":{
                    "runtime":"./clock","numeric":"./numbers","host":"./native"
                }}
            }
    });
    fs::write(&package, manifest.to_string()).unwrap();
    fs::write(
        directory.join("contracts/core.d.ts"),
        "export function nowMs(): number;",
    )
    .unwrap();
    fs::write(
        directory.join("contracts/other.d.ts"),
        "export function nowMs(): number;",
    )
    .unwrap();
    fs::write(
        directory.join("contracts/host.d.ts"),
        "export function emit(value: number): void;",
    )
    .unwrap();
    fs::write(
        directory.join("contracts/scalars.d.ts"),
        "export { f32, type Float as F32 } from './scalar-types.js';",
    )
    .unwrap();
    fs::write(
        directory.join("contracts/scalar-types.d.ts"),
        "declare const brand: unique symbol; \
         export interface Float { readonly [brand]: 'f32'; } \
         export function f32(value: number): Float; \
         export namespace f32 { function toNumber(value: Float): number; }",
    )
    .unwrap();
    let entry = root.path().join("main.ts");
    let source = r#"
        import { nowMs } from "@acme/embedded/clock";
        import { emit } from "@acme/embedded/native";
        import { f32, type F32 } from "@acme/embedded/numbers";
        function seconds(value: F32): F32 { return value; }
        export function main(): number {
            const value = f32.toNumber(seconds(f32(nowMs())));
            emit(value);
            return value;
        }
    "#;
    fs::write(&entry, source).unwrap();
    let options = BuildOptions {
        sdk: Some(directory),
        ..Default::default()
    };
    let generated = check_with_options(&entry, &options).unwrap();
    assert!(generated.contains("sdk.now_ms()"));
    assert!(generated.contains("sdk.emit("));
    assert!(generated.contains("sdk::Result<f32>"));

    fs::write(
        &entry,
        source.replace("@acme/embedded/clock", "@acme/embedded/unrelated"),
    )
    .unwrap();
    let error = check_with_options(&entry, &options).unwrap_err();
    assert!(
        error.contains("unsupported SDK import \"nowMs\""),
        "{error}"
    );

    fs::write(&entry, source).unwrap();
    manifest["embedts"]["contract"] = json!({"abi":S31_ABI});
    fs::write(&package, manifest.to_string()).unwrap();
    let error = check_with_options(&entry, &options).unwrap_err();
    assert!(error.contains("embedts.contract.capabilities"), "{error}");

    manifest["embedts"]["contract"]["capabilities"] = json!({"runtime":"./absent"});
    fs::write(&package, manifest.to_string()).unwrap();
    let error = check_with_options(&entry, &options).unwrap_err();
    assert!(error.contains("must name a package export"), "{error}");
}

#[test]
fn workspace_sdk_can_reference_an_external_dependency() {
    let root = tempfile::tempdir().unwrap();
    sdk(root.path(), S31_ABI);
    let project = root.path().join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(
        project.join("embedts.workspace.json"),
        r#"{"sdk":"../SDK 空 格"}"#,
    )
    .unwrap();
    let entry = project.join("main.ts");
    fs::write(
        &entry,
        "import {nowMs} from '@embedts/sdk/system';export function main():number{return nowMs();}",
    )
    .unwrap();
    assert!(check(entry).unwrap().contains("sdk.now_ms()"));
}

#[test]
fn view_unions_share_one_native_type_and_bounds_are_checked_during_lowering() {
    let root = tempfile::tempdir().unwrap();
    let options = sdk(root.path(), S31_ABI);
    let sdk = options.sdk.as_ref().unwrap();
    let package = sdk.join("package.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&package).unwrap()).unwrap();
    manifest["exports"]["./ui"] = json!("./src/api/view.d.ts");
    manifest["embedts"]["contract"]["capabilities"]["view"] = json!("./ui");
    fs::write(package, manifest.to_string()).unwrap();
    fs::write(sdk.join("src/api/view.d.ts"), "export * from './nodes.js';").unwrap();
    let declarations = sdk.join("src/api/nodes.d.ts");
    let contract = r#"
        export interface Bounds { x: number; y: number; width: number; height: number; }
        export interface ViewNode<A extends string> { readonly action: A; }
        export interface MountedView<A extends string> { readonly click: A; }
        export function button<A extends string>(key: string, text: string, bounds: Bounds, action: A): ViewNode<A>;
        export function mount<A extends string>(nodes: ViewNode<A>[]): Promise<MountedView<A>>;
        export function pollActions<A extends string>(view: MountedView<A>): Promise<A[]>;
    "#;
    fs::write(&declarations, contract).unwrap();
    let entry = root.path().join("main.ts");
    let source = r#"
        import { button, mount, pollActions, type MountedView } from "@embedts/sdk/ui";
        const bounds = { x: 0, y: 0, width: 100, height: 30 };
        function nodes() {
            return [button("a", "A", bounds, "a"), button("b", "B", bounds, "b")];
        }
        function choice(a: boolean) {
            return a ? button("a", "A", bounds, "a") : button("b", "B", bounds, "b");
        }
        function same(view: MountedView<"a"> | MountedView<"b">) { return view; }
        export async function main(): Promise<number> {
            const options = nodes();
            const one = choice(options.length > 1);
            options.push(one);
            const view = await mount([button("other", "A", bounds, "a")]);
            const actions = await pollActions(same(view));
            return actions.length;
        }
    "#;
    fs::write(&entry, source).unwrap();
    let lowered = check_with_options(&entry, &options).unwrap();
    assert!(lowered.contains("sdk::Result<sdk::Array<sdk::view::Node>>"));
    assert!(lowered.contains("sdk::Result<sdk::view::Node>"));
    assert!(lowered.contains("sdk::Result<sdk::view::Mounted>"));

    for (declaration, argument) in [
        ("span: number", "span: 100"),
        ("width: string", "width: \"100\""),
    ] {
        fs::write(
            &declarations,
            contract.replace("width: number", declaration),
        )
        .unwrap();
        fs::write(&entry, source.replace("width: 100", argument)).unwrap();
        let error = check_with_options(&entry, &options).unwrap_err();
        assert!(
            error.contains("view bounds require a number field \"width\""),
            "{error}"
        );
    }
}

#[test]
fn workspace_rust_requires_explicit_root_for_a_sibling_crate() {
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("app");
    let native = root.path().join("scale");
    fs::create_dir(&app).unwrap();
    fs::create_dir(&native).unwrap();
    fs::write(
        app.join("embedts.workspace.json"),
        r#"{"rust":{"rust:scale":{"path":"../scale","types":"../scale/index.d.ts"}}}"#,
    )
    .unwrap();
    fs::write(
        native.join("Cargo.toml"),
        "[package]\nname = \"scale\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(
        native.join("index.d.ts"),
        "export function scale(): number;",
    )
    .unwrap();
    let entry = app.join("main.ts");
    fs::write(
        &entry,
        "import {scale} from 'rust:scale'; export function main(): number { return scale(); }",
    )
    .unwrap();
    let error = check(&entry).unwrap_err();
    assert!(
        error.contains("rust:scale path resolves outside the source workspace"),
        "{error}"
    );
    let options = BuildOptions {
        rust_root: Some(root.path().to_path_buf()),
        ..Default::default()
    };
    assert!(check_with_options(&entry, &options).is_ok());

    #[cfg(unix)]
    {
        let local = app.join("scale");
        fs::create_dir(&local).unwrap();
        fs::copy(native.join("index.d.ts"), local.join("index.d.ts")).unwrap();
        std::os::unix::fs::symlink(native.join("Cargo.toml"), local.join("Cargo.toml")).unwrap();
        fs::write(
            app.join("embedts.workspace.json"),
            r#"{"rust":{"rust:scale":{"path":"scale","types":"scale/index.d.ts"}}}"#,
        )
        .unwrap();
        let error = check(&entry).unwrap_err();
        assert!(
            error.contains("rust:scale Cargo.toml resolves outside the source workspace"),
            "{error}"
        );
    }
}

#[test]
fn incompatible_sdk_fails_before_replacing_a_package() {
    let root = tempfile::tempdir().unwrap();
    let options = sdk(root.path(), 2);
    let entry = root.path().join("main.ts");
    let output = root.path().join("main.etapp");
    fs::write(&entry, "export function main():number{return 42;}").unwrap();
    fs::write(&output, b"previous package").unwrap();
    assert!(build_with_options(entry, &output, &options)
        .unwrap_err()
        .contains("SDK host ABI mismatch"));
    assert_eq!(fs::read(output).unwrap(), b"previous package");
}

#[test]
fn installed_sdk_private_modules_are_type_checked() {
    let root = tempfile::tempdir().unwrap();
    let original = sdk(root.path(), S31_ABI);
    let installed = root.path().join("node_modules/@embedts/sdk");
    fs::create_dir_all(installed.parent().unwrap()).unwrap();
    fs::rename(original.sdk.unwrap(), &installed).unwrap();
    fs::write(
        installed.join("src/api/internal.ts"),
        "export function internal():number{return 'wrong';}",
    )
    .unwrap();
    fs::write(
        installed.join("src/api/system.ts"),
        "import {internal} from './internal.js';export function nowMs():number{return internal();}",
    )
    .unwrap();
    let entry = root.path().join("main.ts");
    fs::write(
        &entry,
        "import {nowMs} from '@embedts/sdk/system';export function main():number{return nowMs();}",
    )
    .unwrap();
    let error = check_with_options(
        entry,
        &BuildOptions {
            sdk: Some(installed),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(
        error.contains("internal.ts") && error.contains("not assignable"),
        "{error}"
    );
}

#[test]
fn rust_imports_link_typed_buffers_and_reject_a_mismatched_crate_signature() {
    let root = tempfile::tempdir().unwrap();
    let options = sdk(root.path(), S31_ABI);
    let sdk = options.sdk.as_ref().unwrap();
    let package = sdk.join("package.json");
    let mut manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(&package).unwrap()).unwrap();
    manifest["exports"]["./numeric"] = json!("./src/api/numeric.d.ts");
    manifest["embedts"]["contract"]["capabilities"]["numeric"] = json!("./numeric");
    fs::write(package, manifest.to_string()).unwrap();
    fs::write(
        sdk.join("src/api/numeric.d.ts"),
        r#"
        declare const brand: unique symbol;
        export interface F32 { readonly [brand]: "f32"; }
        export interface U32 { readonly [brand]: "u32"; }
        export interface F32Buffer {
            readonly [brand]: "buffer";
            get(index: U32): F32;
            push(value: F32): void;
        }
        export function f32(value: number): F32;
        export namespace f32 {
            export function toNumber(value: F32): number;
            export function add(a: F32, b: F32): F32;
        }
        export function u32(value: number): U32;
        export function f32Buffer(capacity: U32): F32Buffer;
        "#,
    )
    .unwrap();
    let app = root.path().join("app");
    let native = app.join("native crate");
    fs::create_dir_all(native.join("src")).unwrap();
    fs::write(
        app.join("embedts.workspace.json"),
        r#"{"rust":{"rust:scale":{"path":"native crate","types":"native crate/index.d.ts"}}}"#,
    )
    .unwrap();
    fs::write(
        app.join("launcher.json"),
        r#"{"id":"mixed-app","entry":"main.ts"}"#,
    )
    .unwrap();
    fs::write(
        native.join("Cargo.toml"),
        "[package]\nname = \"scale\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    fs::write(
        native.join("index.d.ts"),
        r#"
        import type { F32, F32Buffer } from "@embedts/sdk/numeric";
        export function scale(input: F32Buffer, by: F32, enabled: boolean): F32Buffer;
        export function precise(label: string, input: number[]): number[];
        "#,
    )
    .unwrap();
    let lib = native.join("src/lib.rs");
    let rust = r#"
        #![no_std]
        extern crate alloc;
        use alloc::vec::Vec;
        pub fn scale(input: &[f32], by: f32, enabled: bool) -> Result<Vec<f32>, &'static str> {
            if !enabled { return Err("disabled"); }
            Ok(input.iter().map(|x| x * by).collect())
        }
        pub fn precise(label: &str, input: &[f64]) -> Result<Vec<f64>, &'static str> {
            if label != "binary64" { return Err("unexpected label"); }
            Ok(input.to_vec())
        }
    "#;
    fs::write(&lib, rust).unwrap();
    let entry = app.join("main.ts");
    fs::write(
        &entry,
        r#"
        import { f32, u32, f32Buffer, type F32 } from "@embedts/sdk/numeric";
        import { at } from "@embedts/sdk/game";
        import { precise, scale as multiply } from "rust:scale";
        function addOne(value: F32): F32 { return f32.add(value, f32(1)); }
        export function main(): number {
            const input = f32Buffer(u32(2));
            input.push(addOne(f32(20)));
            const scaled = f32.toNumber(multiply(input, f32(2), true).get(u32(0)));
            return at(precise("binary64", [scaled + 0.000000001]), 0);
        }
        "#,
    )
    .unwrap();

    let generated = check_with_options(&entry, &options).unwrap();
    assert!(generated.contains("sdk::Result<f32>"));
    assert!(generated.contains("fn(&[f32], f32, bool)"));
    assert!(generated.contains("fn(&str, &[f64])"));
    assert!(generated.contains("borrow_slice()"));
    let dist = root.path().join("dist");
    build_app_with_options(&app, &dist, &options).unwrap();
    let package = dist.join("mixed-app/main.etapp");
    let previous = fs::read(&package).unwrap();
    assert_eq!(&previous[..8], b"DGTSAOT\0");
    assert!(!dist.join("mixed-app/native crate").exists());

    let staged = root.path().join("staged");
    fs::create_dir(&staged).unwrap();
    let staged_entry = staged.join("main.ts");
    fs::copy(&entry, &staged_entry).unwrap();
    let mut staged_options = BuildOptions {
        workspace: Some(app),
        rust_root: Some(root.path().to_path_buf()),
        locked: true,
        offline: true,
        ..options.clone()
    };
    let rebuilt = staged.join("main.etapp");
    build_with_options(&staged_entry, &rebuilt, &staged_options).unwrap();
    assert_eq!(fs::read(&rebuilt).unwrap(), previous);
    staged_options.rust_root = Some(staged);
    let error = check_with_options(&staged_entry, &staged_options).unwrap_err();
    assert!(
        error.contains("rust:scale path resolves outside --rust-root"),
        "{error}"
    );

    fs::write(
        lib,
        rust.replace("by: f32", "by: f64")
            .replace("x * by", "x * (by as f32)"),
    )
    .unwrap();
    let error = build_with_options(entry, &package, &options).unwrap_err();
    assert!(
        error.contains("mismatched types") && error.contains("f64"),
        "{error}"
    );
    assert_eq!(fs::read(package).unwrap(), previous);
}
