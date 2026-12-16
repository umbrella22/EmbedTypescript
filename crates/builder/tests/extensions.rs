use embedts_builder::{build_app, check};
use serde_json::{json, Value};
use std::fs;

const APP: &str = r#"import { read as query, pulse } from '@acme/instrument/io';
export async function main():Promise<number>{
  const values=await query("left", 2);
  await pulse(true);
  return values.length;
}"#;

fn fixture() -> tempfile::TempDir {
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    fs::create_dir(root.join("instrument")).unwrap();
    fs::write(
        root.join("embedts.workspace.json"),
        r#"{"packages":["instrument"],"profile":"s31"}"#,
    )
    .unwrap();
    fs::write(
        root.join("instrument/package.json"),
        json!({
            "name":"@acme/instrument", "exports":{"./io":"./api.d.ts"},
            "embedts":{"services":{"./io":{
                "read":{"service":"meter.read","version":3},
                "pulse":{"service":"meter.pulse","version":2,"optional":true},
                "idle":{"service":"meter.idle","version":1}
            }}}
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        root.join("instrument/api.d.ts"),
        r#"
      export function read(channel:string,n:number):Promise<number[]>;
      export function pulse(high:boolean):Promise<void>;
      export function idle():Promise<void>;
      export function notRegistered():Promise<boolean>;
    "#,
    )
    .unwrap();
    fs::write(root.join("main.ts"), APP).unwrap();
    fs::write(
        root.join("launcher.json"),
        r#"{"id":"instrument","entry":"main.ts"}"#,
    )
    .unwrap();
    project
}
#[test]
fn arbitrary_service_uses_checked_signature_and_infers_only_called_operations() {
    let project = fixture();
    let root = project.path();
    let entry = root.join("main.ts");
    fs::write(
        root.join("instrument/NOT-A-RESOURCE.txt"),
        "extension metadata",
    )
    .unwrap();
    let code = check(&entry).unwrap();
    assert!(code.contains("meter.read") && code.contains("decode_number"));
    build_app(root, root.join("out")).unwrap();
    assert!(!root.join("out/instrument/instrument").exists());
    let launcher: Value =
        serde_json::from_slice(&fs::read(root.join("out/instrument/launcher.json")).unwrap())
            .unwrap();
    assert_eq!(launcher["requires"], json!({"meter.read":3}));
    assert_eq!(launcher["optional"], json!({"meter.pulse":2}));
    for conflict in [
        json!({"requires":{"meter.read":1}}),
        json!({"optional":{"meter.read":3}}),
        json!({"requires":{"meter.pulse":2}}),
    ] {
        let mut manifest = conflict;
        manifest["id"] = json!("test");
        manifest["entry"] = json!("main.ts");
        fs::write(root.join("launcher.json"), manifest.to_string()).unwrap();
        assert!(build_app(root, root.join("bad"))
            .unwrap_err()
            .contains("conflicts"));
        assert!(!root.join("bad").exists());
    }
}
#[test]
fn malformed_contracts_and_mismatched_calls_fail_during_check() {
    let project = fixture();
    let root = project.path();
    let entry = root.join("main.ts");
    let missing = "import {notRegistered} from '@acme/instrument/io';
        export async function main():Promise<void>{await notRegistered();}";
    for src in [
        APP.replace("\"left\"", "false"),
        APP.replace("await pulse", "pulse"),
        missing.into(),
    ] {
        fs::write(&entry, src).unwrap();
        assert!(check(&entry).is_err());
    }
    fs::write(&entry, APP).unwrap();
    let path = root.join("instrument/package.json");
    let original = fs::read_to_string(&path).unwrap();
    for bad in [
        json!({"service":"","version":1}),
        json!({"service":"input.button","version":1}),
        json!({"service":"a","version":0}),
        json!({"service":"a","version":65536}),
        json!({"service":"a","version":1,"optional":1}),
        json!({"service":"meter.pulse","version":9}),
    ] {
        let mut manifest: Value = serde_json::from_str(&original).unwrap();
        manifest["embedts"]["services"]["./io"]["read"] = bad;
        fs::write(&path, manifest.to_string()).unwrap();
        assert!(check(&entry).is_err());
    }
    fs::write(&path, original).unwrap();
    fs::write(
        root.join("embedts.workspace.json"),
        r#"{"profile":"other"}"#,
    )
    .unwrap();
    assert!(check(&entry).unwrap_err().contains("profile mismatch"));
}

#[test]
fn rejects_ambiguous_or_non_async_declarations() {
    let project = fixture();
    let file = project.path().join("instrument/api.d.ts");
    let entry = project.path().join("main.ts");
    fs::write(&entry,"import { read } from '@acme/instrument/io';export async function main():Promise<void>{await read(1);}").unwrap();
    for signature in [
        "export function read(x:number):number;",
        "export function read(x?:number):Promise<number>;",
        "export function read(...x:number[]):Promise<number>;",
        "export function read<T>(x:T):Promise<number>;",
        "export function read(x:number):Promise<number>;export function read(x:string):Promise<number>;",
        "export function read(x:number):Promise<unknown>;",
        "export function read(x:number):Promise<undefined>;",
        "export function read(x:number):Promise<Promise<number>>;",
        "export function read(x:number):PromiseLike<number>;",
        "export function read(x:number):Promise<'ok'|'error'>;",
        "export function read(x:number):Promise<{level:1}[]>;",
        "export function read(x:number):Promise<true>;",
    ] {
        fs::write(&file,signature).unwrap();
        assert!(check(&entry).is_err(),"{signature}");
    }
}

#[test]
fn extensions_are_bounded_by_the_workspace_and_their_own_export() {
    let project = fixture();
    let root = project.path();
    let entry = root.join("main.ts");
    let config = root.join("embedts.workspace.json");
    for path in ["../instrument", "/instrument"] {
        fs::write(&config, json!({ "packages": [path] }).to_string()).unwrap();
        assert!(check(&entry).unwrap_err().contains("source workspace"));
    }
    fs::write(&config, r#"{"packages":["instrument"]}"#).unwrap();
    fs::copy(root.join("instrument/api.d.ts"), root.join("other.d.ts")).unwrap();
    let package = root.join("instrument/package.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&package).unwrap()).unwrap();
    manifest["exports"]["./io"] = json!("../other.d.ts");
    fs::write(package, manifest.to_string()).unwrap();
    assert!(check(&entry)
        .unwrap_err()
        .contains("invalid TypeScript source export"));
}
