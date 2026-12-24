use embedts_builder::{BuildOptions, check_with_options};
use std::{fs, path::Path};

fn compile(body: &str) -> Result<String, String> {
    let root = tempfile::tempdir().unwrap();
    let entry = root.path().join("main.tsx");
    fs::write(
        &entry,
        format!(
            r#"
        import {{computed, reactive, runPage, signal}} from "@embedts/sdk/view";
        import {{print}} from "@embedts/sdk/system";
        export async function main() {{
            const meter = reactive({{ raw: 123, active: true }});
            {body}
        }}
    "#
        ),
    )
    .unwrap();
    check_with_options(
        entry,
        &BuildOptions {
            sdk: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/sdk")),
            ..Default::default()
        },
    )
}

#[test]
fn callable_computations_preserve_page_guards_and_cold_branches() {
    let page = |text: &str| {
        compile(&format!(
            r#"
        const degrees = computed(() => Math.floor(meter.raw / 10));
        const caption = computed(() => `${{degrees()}} C`);
        await runPage(() => <view>
            <label key="temp" text={{{text}}} x={{0}} y={{0}} width={{80}} height={{30}} />
        </view>, a => {{}}, async () => false);
    "#
        ))
        .unwrap()
    };
    for read in ["caption()", "caption.get()"] {
        let code = page(read);
        assert!(
            code.contains(".to_bits()") && code.contains("::memo("),
            "{code}"
        );
    }
    let cold = page("meter.active ? caption() : 'off'");
    assert!(!cold.contains(".to_bits()"));
    assert!(cold.contains("meter_active.version()") && cold.contains("meter_raw.version()"));
    let nested = compile("const n=computed(()=>meter.raw+1); const clamped=computed(()=>Math.min(n(),10)); print(`${clamped()}`);").unwrap();
    assert_eq!(nested.matches("::memo(").count(), 2);
}

#[test]
fn reject_untracked_or_effectful_callable_computations() {
    for expression in [
        "() => mutable",
        "() => meter.raw++",
        "() => { print('effect'); return meter.raw; }",
        "() => meter.active ? meter.raw : sample()",
        "() => capture(meter.raw)",
        "() => withDefault()",
        "() => field.get()",
        "() => level(tick())",
        "() => level(meter.raw) + mutable",
    ] {
        let error = compile(&format!(
            r#"
            let mutable = 0;
            function sample(): number {{ print("sample"); return 1; }}
            function tick(): number {{ return mutable++; }}
            function capture(n: number) {{ return n + mutable; }}
            function withDefault(n: number = sample()) {{ return n; }}
            function level(n: number) {{ return Math.floor(n / 10); }}
            const field = computed(() => sample());
            const value = computed({expression});
            print(`${{value()}}`);
        "#
        ))
        .unwrap_err();
        assert!(
            error.contains("requires a pure, traceable expression"),
            "{expression}: {error}"
        );
    }
    let error = compile("const value = computed(() => meter.raw); const alias = value; alias();")
        .unwrap_err();
    assert!(error.contains("handles cannot escape"), "{error}");
    let error = compile("const n = signal(1); n();").unwrap_err();
    assert!(error.contains("TS2349"), "{error}");
}
