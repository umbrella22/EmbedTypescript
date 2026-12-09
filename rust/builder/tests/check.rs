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
            "export function main():void { switch (0) { case 0: break; } }",
            "unsupported statement SwitchStatement",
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
fn directive_like_text_inside_literals_does_not_suppress_type_checking() {
    check_source("export function main():number {const text = '/* @ts-ignore */';return 42;}")
        .unwrap();
}
