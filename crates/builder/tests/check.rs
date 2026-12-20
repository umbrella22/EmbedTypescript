use embedts_builder::check;

fn check_source(source: &str) -> Result<String, String> {
    let root = tempfile::tempdir().unwrap();
    let entry = root.path().join("main.ts");
    std::fs::write(&entry, source).unwrap();
    check(entry)
}

#[test]
fn typed_arithmetic_lowers_to_rust() {
    let checked = check_source(
        "function add(x: number, y: number):number{return x+y;} \
         export function main():number{return add(20,22);}",
    )
    .unwrap();
    assert!(checked.contains("pub async fn main"));
    assert!(checked.contains("20"));
    assert!(checked.contains("22"));
}

#[test]
fn integer_fast_paths_keep_the_number_signature() {
    let lowered = check_source(
        "function calculate(x: number, y: number): number {
             return (x % y) + Math.floor(x / 12) + Math.floor(x / y);
         }
         export function main(): number { return calculate(-17.25, 3); }",
    )
    .unwrap();
    assert!(lowered.contains("sdk::Result<f64>"));
    assert!(lowered.contains("sdk::remainder("));
    assert!(lowered.contains("sdk::floor_div("));
    assert!(lowered.contains(", 12)"));
    assert!(lowered.contains("sdk::floor("));
}

#[test]
fn invalid_types_and_unsupported_syntax_are_reported_before_linking() {
    for (source, message) in [
        (
            "export function main():number{return 'wrong';}",
            "not assignable",
        ),
        (
            "export function main(n: number):number{return n;}",
            "function main() with no parameters",
        ),
        (
            "export async function main():Promise<string>{return 'wrong';}",
            "main must return",
        ),
        (
            "export function main():void { do { break; } while (false); }",
            "unsupported statement DoStatement",
        ),
        (
            "export function main():void {} export function onTick():void {}",
            "requires one named export",
        ),
        ("export const answer = 42;", "requires one named export"),
        (
            "import {answer} from './missing'; export function main():number{return answer;}",
            "Cannot find module",
        ),
        (
            "export function main():number {\n// @ts-ignore\n return 'wrong';\n}",
            "suppression comments",
        ),
        (
            "/* @ts-nocheck */ export function main():number{return 'wrong';}",
            "suppression comments",
        ),
    ] {
        let error = check_source(source).unwrap_err();
        assert!(error.contains(message), "{source}\n{error}");
    }
}

#[test]
fn unsupported_array_boundaries_report_the_typescript_location() {
    for (body, message) in [
        (
            "function all(v: number, i: number, xs: number[]) { return xs.length; }\nreturn [1].map(all).length;",
            "map callbacks support at most two parameters",
        ),
        (
            "const points = [{x: 1, y: 2}]; function size(xs: {x: number}[]) { return xs.length; }\nreturn size(points);",
            "cannot change the element representation of a shared array",
        ),
    ] {
        let error = check_source(&format!("export function main(): number {{\n{body}\n}}"))
            .unwrap_err();
        assert!(error.contains("main.ts:3:") && error.contains(message), "{error}");
    }
}

#[test]
fn directive_like_text_inside_literals_does_not_suppress_type_checking() {
    check_source("export function main():number {const text = '/* @ts-ignore */';return 42;}")
        .unwrap();
}

#[test]
fn relative_imports_are_scoped_once_and_type_edges_are_erased() {
    let root = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(root.path().join(name), text).unwrap();
    write(
        "store.ts",
        "export let state=1234567; export function next():number{state++;return state;}",
    );
    write(
        "a.ts",
        "import {next} from './store';export function read():number{return next();}",
    );
    write(
        "b.ts",
        "import {next as get} from './store';export function read():number{return get()+1;}",
    );
    write(
        "types.ts",
        "export type T=number;export const erased=7654321;",
    );
    write("main.ts", "import {read as a} from './a'; import {read as b} from './b'; import type {T} from './types';export function main():T{return a()+b();}");
    let rust = check(root.path().join("main.ts")).unwrap();
    assert_eq!(rust.matches("1234567").count(), 1);
    assert!(!rust.contains("7654321"));
}

#[test]
fn local_modules_fail_at_the_import_or_actual_source_line() {
    let root = tempfile::tempdir().unwrap();
    let app = root.path().join("app");
    std::fs::create_dir(&app).unwrap();
    let main = app.join("main.ts");
    std::fs::write(
        &main,
        "import {read} from './dep';export function main():number{return read();}",
    )
    .unwrap();
    for (dep, reason) in [
        (
            "import {main} from './main';export function read():number{return main();}",
            "cyclic application import",
        ),
        (
            "// @ts-nocheck\nexport function read():number{return 1;}",
            "suppression comments",
        ),
        (
            "export function read():number{\n  do { return 3; } while (false);\n}",
            "dep.ts:2:3:",
        ),
        (
            "export function read():number{return 'wrong';}",
            "not assignable",
        ),
    ] {
        std::fs::write(app.join("dep.ts"), dep).unwrap();
        let error = check(&main).unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
    std::fs::write(root.path().join("shared.ts"), "export const value=42;").unwrap();
    std::fs::write(
        &main,
        "import { value } from '../shared';export function main():number{return value;}",
    )
    .unwrap();
    assert!(check(&main).unwrap_err().contains("inside the source root"));
    std::fs::write(root.path().join("launcher.json"), "{}").unwrap();
    check(&main).unwrap();
}

#[test]
fn reject_unsupported_promise_and_exception_control_flow_before_linking() {
    for (code,expected) in [
        ("async function f():Promise<void>{} export async function main():Promise<void>{f();}","await"),
        ("export function main():void{try{throw new Error('failure');} catch (e) {e;}}","String(error)"),
        ("export function main():void{throw 42;}","throw requires new Error"),
        ("export function main():void{label: while(true){try{break label;}catch{}}}","unsupported statement"),
        ("async function yes(n:number):Promise<boolean>{return true;} export function main():number{return [1].findIndex(yes);}","callbacks must be synchronous"),
    ] {let error=check_source(code).unwrap_err();assert!(error.contains(expected),"{error}");}
    check_source(
        "export function main():void{while(true){try{while(true){break;}}catch{break;}break;}}",
    )
    .unwrap();
}

#[test]
fn unsupported_data_boundaries_reject_the_source_before_linking() {
    for (body, message) in [
        ("const { x, ...rest } = { x: 1, y: 2 };", "rest bindings"),
        (
            "const xs = [1,2]; const [first, ...tail] = xs;",
            "rest bindings",
        ),
        ("const xs = [1]; const x = xs['0'];", "numeric index"),
        ("const xs = new Set<{ x: number }>();", "Set requires"),
        ("const m = new Map<{}, number>();", "Map requires"),
        (
            "const m = new Map<string, number | undefined>();",
            "Map requires",
        ),
        (
            "const m = new Map<string, number>([['a',1]]);",
            "empty constructor",
        ),
        (
            "const p = { x: 1 }; const key = \"x\"; const found = key in p;",
            "in requires a declared data field",
        ),
        (
            "function read(a?: number | string | null): number { return 0; }",
            "cannot represent type",
        ),
        (
            "const xs = [1]; xs.map((x = 3) => x);",
            "callback parameters",
        ),
        (
            "function f(n?: number) {return n ?? 0;} [1].map(f);",
            "callback parameters",
        ),
        (
            "function f(...xs: number[]) {return xs.length;} f(...[1]);",
            "spread arguments",
        ),
        (
            "const xs: (number | undefined)[] = [0]; xs[0] = 1;",
            "nonoptional elements",
        ),
        (
            "type Rows = Rows[]; function f(rows: Rows) {}",
            "recursive array types",
        ),
        (
            "interface Link { next?: Link } function f(link: Link) {}",
            "recursive value records",
        ),
        (
            "switch (1) { case 1: const y = 1; break; }",
            "wrap declarations",
        ),
        (
            "try {} catch (e) { if (e instanceof Error) e.stack; }",
            "only name and message",
        ),
    ] {
        let source = format!("export function main(): void {{\n{body}\n}}");
        let error = check_source(&source).unwrap_err();
        assert!(
            error.contains("main.ts:2:") && error.contains(message),
            "{source}\n{error}"
        );
    }
}

#[test]
fn array_elisions_and_optional_field_defaults_are_checked() {
    check_source(
        "export function main(): number {
        const data: { sample?: number[] } = {};
        const { sample = [0, 1] } = data;
        const [, second, missing = 5] = sample;
        return (second ?? 0) + missing;
    }",
    )
    .unwrap();
}

#[test]
fn data_layout_limits_cover_deep_and_wide_shapes() {
    fn layout(depth: usize, branching: bool) -> String {
        let mut src = String::from("interface R0 { n: number }\n");
        for i in 1..depth {
            let prev = i - 1;
            let extra = if branching {
                format!("; b: R{prev}")
            } else {
                String::new()
            };
            src.push_str(&format!("interface R{i} {{ a: R{prev}{extra} }}\n"));
        }
        format!(
            "{src}function take(x: R{}) {{}} export function main(): void {{}}",
            depth - 1
        )
    }
    check_source(&layout(32, false)).unwrap();
    for (src, reason) in [
        (layout(33, false), "32 nested"),
        (layout(20, true), "1024 expanded"),
    ] {
        let e = check_source(&src).unwrap_err();
        assert!(e.contains(reason), "{e}");
    }
}

#[test]
fn product_record_names_do_not_select_builtin_collection_methods() {
    check_source("interface Map { value:number } interface Set { row: Map }
                  export function main(): number { const s: Set = {row:{value:2}}; return s.row.value; }").unwrap();
}
