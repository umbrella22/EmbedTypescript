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
            sdk: Some(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../typescript/packages/sdk"),
            ),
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
fn scenes_only_specialize_proven_rectangles() {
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
    for fallback in [
        tile.repeat(33),
        tile.replace("x={0}", "x={next()}"),
        tile.replace("x={0}", "radius={1} x={0}"),
        format!("{tile}<text x={{0}} y={{2}} text=\"Hi\" />"),
    ] {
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
    assert_eq!(src.matches("list.rect(").count(), 32);
    assert_eq!(src.matches("sdk::view::Node::new(").count(), 1);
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
