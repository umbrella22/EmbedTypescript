use embedts_builder::{BuildOptions, check_with_options};
use std::{fs, path::Path};

fn check(files: &[(&str, &str)]) -> Result<String, String> {
    let root = tempfile::tempdir().unwrap();
    for (name, source) in files {
        fs::write(root.path().join(name), source).unwrap();
    }
    check_with_options(
        root.path().join(files[0].0),
        &BuildOptions {
            sdk: Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../packages/sdk")),
            ..Default::default()
        },
    )
}
fn tsx(body: &str) -> Result<String, String> {
    check(&[(
        "main.tsx",
        &format!(
            r#"import {{ open, rgb }} from "@embedts/sdk/display";
    export function main(): void {{ const s=open(); {body} }}"#
        ),
    )])
}

#[test]
fn folds_literal_colors_at_all_surface_boundaries() {
    let lowered = tsx(
        r##"const ink=rgb("#abc"); s.begin("#aabbcc"); s.line(1,2,3,4,"rgb(170, 187, 204)");
         s.text(1,2,"Title",{color:"#ABC"}); <canvas screen={s}>
         <rect x={1} y={2} width={3} height={4} fill={true ? "#abc" : ink} />
         </canvas>;"##,
    )
    .unwrap();
    assert_eq!(lowered.matches("4289379276_f64").count(), 5);
    for raw in ["#abc", "#ABC", "rgb(", "jsx-runtime"] {
        assert!(!lowered.contains(raw));
    }
    for bad in [
        r##"rgb("#ffaabbcc");"##,
        r##"s.begin("#12xyz3");"##,
        r#"s.rect(1,2,3,4,"rgb(256,2,3)");"#,
        r##"const c = "#abc"; s.begin(c);"##,
    ] {
        let e = tsx(bad).unwrap_err();
        assert!(e.contains("main.tsx:") && !e.contains("panicked"), "{e}");
    }
}

#[test]
fn layout_is_static_and_nested_and_expressions_keep_source_order() {
    let src=tsx(r##"function order(x:number):number{return x;}
        <canvas screen={s}>
        <row x={1} y={2} width={24} height={16} padding={1} gap={1}>
          <rect fill="#123" />
          <column gap={2}><rect fill="#123" /><rect fill="#456" /></column>
        </row>
        <pad width={order(31)} y={order(32)} x={order(33)} height={order(34)} fill="#fff" text="go" />
        </canvas>;"##).unwrap();
    assert!(src.contains("p_width=11_f64"));
    assert!(src.contains("p_height=6_f64"));
    let mut last = 0;
    for n in 31..=34 {
        let term = format!("_order({n}.0_f64)");
        assert_eq!(src.matches(&term).count(), 1);
        let i = src.find(&term).unwrap();
        assert!(i > last);
        last = i;
    }
}

#[test]
fn view_borrows_only_static_text_and_canvas_can_borrow_until_draw() {
    let code = tsx(r#"
        let n = 0;
        function next(): string { n++; return `#${n}`; }
        const page = <view>
          <column x={0} y={0} width={40} height={40}>
            <button key="go" text="开始" onClick="start" />
            <label key="label" text={n === 0 ? "zero" : next()} />
          </column>
        </view>;
        const stable = next();
        let mutable = stable;
        <canvas screen={s}>
          <text x={0} y={0} fontSize={16} color={0} text="Canvas" />
          <text x={0} y={10} text={stable} />
          <text x={0} y={20} text={mutable} />
        </canvas>;
    "#)
    .unwrap();
    for literal in ["go", "开始", "start", "label", "zero"] {
        assert!(code.contains(&format!("Cow::Borrowed({literal:?})")));
    }
    assert_eq!(code.matches("Cow::Owned(").count(), 2);
    assert!(code.contains("else { alloc::borrow::Cow::Owned("));
    assert_eq!(code.matches("_next()?").count(), 2);
    assert!(code.contains(r#"Cow::Borrowed("Canvas")"#));
    assert!(code.contains("_stable.as_str()"));
    assert!(code.contains("_mutable.borrow().clone()"));
    assert_eq!(code.matches("jsx_screen.text_ref(").count(), 3);
}

#[test]
fn fail_closed_on_invalid_layout_mixed_backends_and_unstable_keys() {
    for (body, expected) in [
        (
            r#"const a=<view><row x={1} y={1} width={2} height={2} gap={3}><label key="a" text="1"/><label key="b" text="2"/></row></view>;"#,
            "no space",
        ),
        (
            r#"const a=<view><row x={1} y={1} width={9} height={2}><label key="a" text="1"/><label key="a" text="2"/></row></view>;"#,
            "duplicate view key",
        ),
        (r#"const a=<canvas screen={s} />;"#, "standalone"),
        (
            r#"<canvas screen={s}><label key="x" text="X"/></canvas>;"#,
            "backend",
        ),
        (
            r#"const a=<view><label key="x" text="X"/></view>;"#,
            "requires x",
        ),
        (
            r#"const a=<view><label key="x" text="X" x={0} y={0} width={5} height={6} data-foo="typo"/></view>;"#,
            "named TSX",
        ),
        (r#"const a=<view>ignored</view>;"#, "expected a TSX element"),
        (
            r#"const attrs={key:"x",text:"X"}; const a=<view><label {...attrs}/></view>;"#,
            "spread",
        ),
    ] {
        let e = tsx(body).unwrap_err();
        assert!(e.contains(expected), "{body}: {e}");
    }
}

#[test]
fn declarations_never_become_entry_points() {
    for file in ["entry.d.ts", "entry.d.tsx"] {
        let e = check(&[(file, "export function main():void {}")]).unwrap_err();
        assert!(e.contains("not a declaration"), "{e}");
    }
}

#[test]
fn inline_callbacks_must_have_a_stable_dispatch_site() {
    for (handler, expected) in [
        ("async () => {}", "synchronous"),
        ("() => 42", "must return void"),
        ("\"refresh\"", "synchronous"),
    ] {
        let source = format!(
            r#"import {{runView}} from "@embedts/sdk/view";
            export async function main():Promise<void>{{
                await runView(()=><view><button key="k" onClick={{{handler}}} text="Test" x={{0}} y={{0}} width={{20}} height={{10}}/></view>);
            }}"#
        );
        let error = check(&[("main.tsx", &source)]).unwrap_err();
        assert!(error.contains(expected), "{handler}: {error}");
    }
    let err=tsx(r#"const a=<view><button key="k" text="ok" onClick={()=>{}} x={1} y={1} width={4} height={5}/></view>;"#).unwrap_err();
    assert!(err.contains("inline onClick requires runView"));
}

#[test]
fn page_lifetimes_are_explicit_and_checked() {
    let lowered = check(&[("main.tsx", r#"import {mount, unmount} from "@embedts/sdk/view";
        export async function main(): Promise<void> {
          const m=await mount(<view><label key="x" text="ok" x={1} y={1} width={4} height={5}/></view>);
          await unmount(m);
        }"#)]).unwrap();
    assert!(lowered.contains("sdk::view::unmount"));
    for hook in ["onMount=\"\"", "onUnmount={true ? 'a' : 'b'}"] {
        let err = tsx(&format!(r#"const v=<view {hook}><label key="x" text="ok" x={{1}} y={{1}} width={{4}} height={{5}}/></view>;"#)).unwrap_err();
        assert!(err.contains("lifecycle actions"), "{err}");
    }
}

#[test]
fn state_is_lexical_and_dependencies_follow_checked_symbols() {
    let main = |body: &str| {
        check(&[(
            "main.tsx",
            &format!(
                r#"import {{signal as state, computed}} from "@embedts/sdk/view";
        export function main():void {{ {body} }}"#
            ),
        )])
    };
    let code=main("const x=state(1); const y=computed(()=>x.get()+1); const z=computed(()=>y.get()+x.get()); const n=z.get();").unwrap();
    assert_eq!(code.matches("sdk::reactive::memo").count(), 2);
    assert_eq!(code.matches(".version()").count(), 2);
    let code =
        main("let n=1; const x=state(1); const y=computed(()=>x.get()+n); n++; const r=y.get();")
            .unwrap();
    assert!(!code.contains("::memo("));
    for source in [
        "let x=state(0);",
        "const x=state(1); const y=x;",
        "const y=computed(async()=>1);",
        "const y=state(0); y.set('bad');",
    ] {
        assert!(main(source).is_err(), "{source}");
    }
}

#[test]
fn computed_blocks_require_pure_tests_and_returns_on_every_path() {
    let compile = |body: &str| {
        check(&[(
            "main.tsx",
            &format!(
                r#"import {{computed, signal}} from "@embedts/sdk/view";
                import {{print}} from "@embedts/sdk/system";
                export function main():void {{
                    const gate=signal(false); const x=signal(1); const y=signal(2);
                    let mutable=3;
                    const result=computed(()=>{{ {body} }});
                    const value=result.get();
                }}"#
            ),
        )])
        .unwrap()
    };
    for body in [
        "if (gate.get()) return x.get(); return y.get();",
        "if (gate.get()) { if (x.get()>0) return 1; } else { return 2; } return y.get();",
        "if (gate.get()) { return x.get(); } else if (x.get()>0) return y.get(); else return 3;",
    ] {
        let code = compile(body);
        assert!(code.contains("::memo("), "{body}");
        assert_eq!(code.matches(".version()").count(), 3, "{body}");
    }
    for body in [
        "if (gate.get()) return 0; print('effect'); return 1;",
        "if (gate.get()) { x.set(3); return 0; } return 1;",
        "if (gate.get()) return mutable; return 1;",
        "if (mutable === 3) return 1; return 2;",
        "if (gate.get()) throw new Error('cold'); return 1;",
    ] {
        let code = compile(body);
        assert!(
            !code.contains("::memo(") && !code.contains("::stable("),
            "{body}"
        );
    }
}

#[test]
fn output_versions_require_a_guard_that_can_skip_and_must_not_force_cold_reads() {
    let compile = |expression: &str, text: &str| {
        check(&[("main.tsx", &format!(r#"
            import {{computed, signal, runPage}} from "@embedts/sdk/view";
            export async function main():Promise<void> {{
                const n=signal(40); const limit=signal(30); const show=signal(false);
                const level=computed(()=>{expression});
                await runPage(() => <view>
                    <label key="status" text={{{text}}} x={{0}} y={{0}} width={{200}} height={{40}}/>
                </view>, action=>{{}}, async()=>false);
            }}"#))]).unwrap()
    };
    let rounded = "Math.floor(n.get() / 10)";
    let code = compile(rounded, "`${level.get()}`");
    assert!(code.contains(".to_bits()") && !code.contains("::stable("));
    // Never evaluate a cold read just to build a guard. A complete raw
    // bypass has no use for a second guard either.
    for text in [
        "show.get() ? `${level.get()}` : 'off'",
        "`${n.get()}:${level.get()}`",
    ] {
        let code = compile(rounded, text);
        assert!(code.contains("let v=[v0_n.version()") && !code.contains(".to_bits()"));
    }
    let code = compile("Math.abs(show.get() ? n.get() : 1)", "`${level.get()}`");
    assert!(code.contains("::memo(") && !code.contains(".to_bits()"));
    let code = compile("Math.max(0, Math.sin(n.get()))", "`${level.get()}`");
    assert!(!code.contains("seen_") && !code.contains("::memo("));

    let level = "n.get() < 30 ? 'low' : 'ok'";
    let code = compile(level, "level.get()");
    assert_eq!(code.matches("::stable(").count(), 1);
    assert!(code.contains("sdk::Result<&'static str>"));
    assert!(code.contains("let v=[output_v3_level.version()?]"));
    let code = compile("show.get() ? 'live' : 'hold'", "level.get()");
    assert!(code.contains("::memo(") && !code.contains("::stable("));
    assert!(code.contains("let v=[v2_show.version()]"));
    for (expr, text) in [
        (level, "`${level.get()}:${n.get()}`"),
        (level, "show.get() ? level.get() : 'off'"),
        ("n.get() < 30", "(show.get() && level.get()) ? 'on' : 'off'"),
        ("n.get() < 30", "(show.get() || level.get()) ? 'on' : 'off'"),
        ("n.get() * 2", "`${level.get()}`"),
    ] {
        let code = compile(expr, text);
        assert!(
            code.contains("::memo(") && !code.contains("::stable("),
            "{text}"
        );
        assert!(code.contains("let v=[v0_n.version()"), "{text}");
    }
    // A partial bypass must keep both edges. The limit can cross n while
    // n stays constant; n can change without crossing the limit.
    let code = compile("n.get() < limit.get()", "`${n.get()}:${level.get()}`");
    assert!(code.contains("let v=[v0_n.version(),output_v3_level.version()?]"));
    let code = compile("n.get() < 30 ? 0 : 1", "`${level.get()}`");
    assert_eq!(code.matches("sdk::reactive::same_number").count(), 3);
}

#[test]
fn tracked_page_resolves_shared_and_native_bits_before_allocating_edits() {
    let code = check(&[(
        "main.tsx",
        r#"
        import {runPage, signal} from "@embedts/sdk/view";
        export async function main(): Promise<void> {
            const name = signal("A");
            await runPage(() => <view>
                <column x={0} y={0} width={200} height={120}>
                    <label key="a" text={name.get()} />
                    <label key="fixed" text="fixed" />
                    <label key="b" text={name.get()} />
                </column>
            </view>, action=>{}, async()=>false);
        }"#,
    )])
    .unwrap();
    assert_eq!(code.matches("v0_name.version()").count(), 1);
    let native = code.find("changed & 7u32").unwrap();
    let shared = code.find("mask |= 5u32").unwrap();
    let clean = code.find("if mask==0").unwrap();
    let allocate = code.find("with_capacity(mask.count_ones()").unwrap();
    let first = code.find("let p_key=").unwrap();
    assert!(native < shared && shared < clean && clean < allocate && allocate < first);
}

#[test]
fn share_version_checks_only_until_the_next_untracked_node() {
    let code = check(&[("main.tsx", include_str!("../guard_order.tsx"))]).unwrap();
    assert_eq!(code.matches("output_v1_ready.version()?").count(), 2);
    assert!(code.contains("mask & (1u32 << 1)"));
    assert!(!code.contains("if mask==0"));
    let before = code.find("output_v1_ready.version()?").unwrap();
    let write = code.find("_write()?").unwrap();
    let after = code.rfind("output_v1_ready.version()?").unwrap();
    assert!(before < write && write < after);
}

#[test]
fn theme_pixels_and_widget_budgets_are_compile_time_inputs() {
    let tree = |theme: &str, child: &str| {
        tsx(&format!(
            r#"const v=<view {theme}><column x={{0}} y={{0}} width={{100}} height={{200}}>{child}</column></view>;"#
        ))
    };
    let theme = r##"theme={{color:"#123",accent:"rgb(20, 30, 40)",font:"title",radius:7,gap:8,padding:2}}"##;
    let child = r##"<image key="a" src="#f00 #0f0; #00f #fff"/><progress key="b" value={88}/>"##;
    let generated = tree(theme, child).unwrap();
    assert!(generated.contains("image:&[2, 2, 0, 248, 224, 7, 31, 0, 255, 255]"));
    assert!(generated.contains("font:2,radius:7"));
    assert!(generated.contains("p_height=94_f64"));
    assert!(!generated.contains("#f00") && !generated.contains("rgb("));
    for bad in [
        "theme={{radius:255}}",
        "theme={{font:'unknown'}}",
        "theme={{color:'not-a-color'}}",
        "theme={{gap:1+2}}",
    ] {
        assert!(tree(bad, child).is_err(), "{bad}");
    }
    for bad in [
        r##"<image key="a" src="#f00; #123 #fff"/>"##,
        r#"<progress key="a" value={101}/>"#,
        r#"<slider key="a" value={0} onChange=""/>"#,
        r#"<icon key="a" glyph="ab"/>"#,
    ] {
        assert!(tree("", bad).is_err(), "{bad}");
    }
    let labels = |n| {
        (0..n)
            .map(|i| format!(r#"<label key="x{i}" text="x"/>"#))
            .collect::<String>()
    };
    assert!(tree("", &labels(32)).is_ok());
    assert!(tree("", &labels(33)).unwrap_err().contains("32 widgets"));
}

#[test]
fn graphics_constants_cache_only_complete_scalar_keys() {
    let src = check(&[(
        "main.tsx",
        r##"
        import {open} from "@embedts/sdk/display";
        let step = 1;
        function tick():number { step++; return step; }
        function Gauge(p: { value:number, hot:boolean }) {
            const x = Math.sin(p.value);
            const caption = `${p.hot ? "!" : ""}${p.value}`;
            const moving = `${step}`;
            const effect = `${tick()}`;
            return <><text x={x} y={2} text={caption + moving + effect}/></>;
        }
        export async function main() {
            const s=open();
            await s.present(<scene clear="#000"><Gauge value={2} hot={false}/></scene>);
            s.close();
        }"##,
    )])
    .unwrap();
    assert_eq!(src.matches("sdk::reactive::Last::empty()").count(), 2);
    assert_eq!(src.matches(".read_repeated(").count(), 1);
    assert!(src.contains(".f_hot)") && src.contains(".f_value)"));
    assert!(src.contains(".begin(") && !src.contains(".mixed("));
}

#[test]
fn scenes_only_specialize_proven_commands() {
    let scene = |body: &str| {
        check(&[(
            "main.tsx",
            &format!(
                r##"
        import {{ open }} from "@embedts/sdk/display";
        export async function main():Promise<void> {{
          const s=open(); let calls=0;
          function next():number {{ calls++; return calls; }}
          await s.present(<scene clear="#000">{body}</scene>);
          s.close();
        }}"##
            ),
        )])
    };
    let tile = r##"<rect x={0} y={2} width={8} height={4} fill="#fda" />"##;
    assert!(scene(&tile.repeat(32)).unwrap().contains(".scene("));
    for (content, constructor) in [
        (
            tile.replace("x={0}", "radius={1} x={0}"),
            "Primitive::rounded",
        ),
        (
            format!("{tile}<text x={{0}} y={{2}} text=\"Hi\" />"),
            "Primitive::text",
        ),
    ] {
        let code = scene(&content).unwrap();
        assert!(code.contains(".mixed(") && code.contains(constructor));
    }
    for fallback in [
        tile.repeat(33),
        tile.replace("x={0}", "x={next()}"),
        format!("{tile}<text x={{next()}} y={{2}} text=\"Hi\" />"),
    ] {
        assert!(!scene(&fallback).unwrap().contains(".mixed("));
        let code = scene(&fallback).unwrap();
        assert!(code.contains(".begin(") && code.contains(".fill_") && !code.contains(".scene("));
    }
}

#[test]
fn embedded_canvas_is_one_keyed_node_and_never_an_implicit_screen() {
    let lower = |children: &str| {
        tsx(&format!(
            r##"const v=<view><row x={{1}} y={{2}} width={{32}} height={{40}}><canvas key="c" clear="#123">{children}</canvas></row></view>;"##
        ))
    };
    let rect = r##"<rect width={9} y={1} x={-3} height={2} fill="#abc" />"##;
    let src = lower(&rect.repeat(32)).unwrap();
    assert_eq!(src.matches("sdk::view::Paint::literal(").count(), 32);
    assert_eq!(src.matches("list.append_static(").count(), 1);
    assert_eq!(src.matches("list.rect(").count(), 0);
    let dynamic = lower(&rect.replace("-3", "1+2").repeat(32)).unwrap();
    assert_eq!(dynamic.matches("list.rect(").count(), 32);
    assert_eq!(src.matches("sdk::view::Node::from_parts(").count(), 1);
    assert!(!src.contains("jsx_screen"));
    for (child, expected) in [
        (&rect.repeat(33)[..], "32 rectangles"),
        (
            r#"<button key="x" text="x" onClick="action" />"#,
            "flat <rect>",
        ),
        (
            r##"<rect x={1} y={2} width={3} height={4} fill="#abc" radius={1}/>"##,
            "unexpected radius",
        ),
        (
            r##"<rect x={1} y={2} width={3} fill="#abc"/>"##,
            "requires height",
        ),
    ] {
        assert!(lower(child).unwrap_err().contains(expected));
    }
    assert!(tsx(r#"const v=<view><canvas screen={s}/></view>;"#).is_err());
    assert!(tsx(r##"<canvas key="x" clear="#000" x={0} y={0} width={1} height={1}/>;"##).is_err());
}

#[test]
fn component_slots_follow_symbols_and_fall_back_before_skipping_effects() {
    let lower = |body: &str, arg: &str| {
        check(&[
            ("main.tsx", &format!(r#"
                import {{runPage,signal}} from "@embedts/sdk/view";
                import {{Row as Readout}} from "./Row";
                import {{print}} from "@embedts/sdk/system";
                function trace(x: string): string {{ print(x); return x; }}
                export async function main(): Promise<void> {{
                    const p=signal("idle");
                    await runPage(() => <view><Readout status={{{arg}}}/></view>, a=>{{}},async()=>false);
                }}"#)),
            ("Row.tsx", &format!(r#"import {{print}} from "@embedts/sdk/system";
                export function Row(p: {{status: string}}) {{ {body} }}"#)),
        ]).unwrap()
    };
    let label = r#"<label key="mode" text={p.status} x={0} y={0} width={90} height={20}/>"#;
    let simple = format!("return <view>{label}</view>;");
    let src = lower(&simple, "p.get()");
    assert!(src.contains("Frame::Patch(") && !src.contains("Frame::Full("));
    for (body,arg) in [
        (simple.clone(),"trace(p.get())"),
        (format!("print(p.status); {simple}"),"p.get()"),
        (format!(r#"return <view onMount="log">{label}</view>;"#),"p.get()"),
        (format!("return <view>{}{}</view>;",label,label.replace("mode","again")),"p.get()"),
        (r#"return <view><label key="x" text="unused" x={0} y={0} width={20} height={20}/></view>;"#.into(),"trace(p.get())"),
    ] {
        assert!(lower(&body,arg).contains("Frame::Full("),"{body} {arg}");
    }
}

#[test]
fn expanded_slots_never_overflow_the_page_mask() {
    for count in [32, 33] {
        let labels = (0..count - 1)
            .map(|i| {
                format!(
                    r#"<label key="k{i}" text="x" x={{0}} y={{{i}}} width={{40}} height={{1}}/>"#
                )
            })
            .collect::<String>();
        let code = check(&[("main.tsx",&format!(r#"
            import {{runPage}} from "@embedts/sdk/view";
            function Keys() {{ return <view>{labels}</view>; }}
            export async function main(): Promise<void> {{
                await runPage(()=><view><Keys/><label key="end" text="Y" x={{40}} y={{0}} width={{40}} height={{1}}/></view>, a=>{{}},async()=>false);
            }}"#))]).unwrap();
        assert_eq!(code.contains("Frame::Patch("), count == 32);
        assert_eq!(code.contains("Frame::Full("), count == 33);
    }
}

#[test]
fn constant_paint_runs_do_not_cross_dynamic_or_invalid_rectangles() {
    let render = |mid: &str| {
        let first = r##"<rect x={0} y={2} width={65535} height={1} fill="#fb0"/>"##;
        let last = r##"<rect x={32767} y={1} width={2} height={0} fill="rgb(0,0,255)"/>"##;
        tsx(&format!(r##"const n=2;
          const v=<view><canvas key="swatch" clear="#000" x={{0}} y={{0}} width={{100}} height={{30}}>
              {first}{first}<rect x={{{mid}}} y={{0}} width={{1}} height={{1}} fill="#fff"/>{last}{last}
          </canvas></view>;"##)).unwrap()
    };
    for mid in ["n", "32768", "1.5"] {
        let src = render(mid);
        assert_eq!(src.matches("list.append_static(").count(), 2);
        assert_eq!(src.matches("list.rect(").count(), 1);
        assert!(src.find("list.append_static(") < src.find("list.rect("));
        assert!(src.rfind("list.append_static(") > src.find("list.rect("));
    }
}

#[test]
fn integer_induction_requires_a_proof_for_the_whole_loop() {
    let compile = |body: &str| {
        check(&[("count.ts", &format!("export function main() {{ {body} }}"))]).unwrap()
    };
    for body in [
        "for (let i = -0; i < 4; i++) {}",
        "for (let i = 0; i < 4; i += 0.5) {}",
        "for (let i = 0; i < 4; i += 0) {break;}",
        "for (let i = 0; i < 4; --i) {break;}",
        "for (let i = 0; i < 4; i++) { i = i + 1; }",
        "for (let i = 0; i < 4; i++) { function bump() { ++i; } bump(); }",
        "let end = 4; for (let i = 0; i < end; i++) { end--; }",
        "let i = 0; for (; i < 4; i++) {}",
    ] {
        let code = compile(body);
        assert!(code.contains("let mut first = true;"), "{body}");
        assert!(!code.contains("while cursor"), "{body}");
    }

    for body in [
        "for (let i = 2147483646; i < 2147483647; i += 2) {}",
        "for (let i = -2147483647; i >= -2147483647; i -= 2) {}",
        "for (let i = -2147483646; i >= -2147483648; i -= 2) {}",
    ] {
        let code = compile(body);
        assert!(code.contains(".checked_add("), "{body}");
        assert!(!code.contains("cursor +="), "{body}");
    }

    let code = compile(
        "const xs = [7,8,9];
         for (let i = -4; i <= 4; i += 2) {
           const even = (i + 4) / 2;
           const maybe = (i + 4) / 3;
           const exact = xs[even]!;
           const fraction = xs[maybe]!;
           const signed = xs[i]!;
         }",
    );
    assert_eq!(code.matches("sdk::at_index(").count(), 1);
    assert_eq!(code.matches("sdk::at(").count(), 2);
}
