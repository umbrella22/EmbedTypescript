//! Opaque CSS literals are compiler inputs, never device strings.
use super::{unparenthesized, Ast, Kind, Lower, ValueKind};
use crate::Result;

pub(super) fn parse(value: &str) -> Option<u32> {
    let value = value.trim();
    let rgb = if let Some(digits) = value.strip_prefix('#') {
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let n = u32::from_str_radix(digits, 16).ok()?;
        match digits.len() {
            3 => ((n & 0xf00) << 8 | (n & 0xf0) << 4 | (n & 0xf)) * 17,
            6 => n,
            _ => return None,
        }
    } else {
        let body = value.strip_prefix("rgb(")?.strip_suffix(')')?;
        let channel = |s: &str| {
            let s = s.trim();
            s.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| s.parse::<u8>().ok())
                .flatten()
                .map(u32::from)
        };
        let mut parts = body.split(',');
        let [r, g, b] = [
            channel(parts.next()?)?,
            channel(parts.next()?)?,
            channel(parts.next()?)?,
        ];
        if parts.next().is_some() {
            return None;
        }
        r << 16 | g << 8 | b
    };
    Some(0xff00_0000 | rgb)
}

impl Lower<'_> {
    pub(super) fn color(&mut self, node: Ast, opaque: bool) -> Result<String> {
        let node = unparenthesized(node);
        match node.kind() {
            Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral => {
                let n = parse(node.text()).ok_or_else(|| self.error(node, "expected #rgb, #rrggbb or rgb(0..255, 0..255, 0..255); alpha is unsupported"))?;
                Ok(format!("{n}_f64"))
            }
            Kind::ConditionalExpression => {
                let c = node.as_conditional_expression();
                let test = self.condition(c.condition())?;
                let yes = self.color(c.when_true(), opaque)?;
                let no = self.color(c.when_false(), opaque)?;
                Ok(format!("(if {test} {{ {yes} }} else {{ {no} }})"))
            }
            _ if self.kind_at(node) == ValueKind::Number => {
                let v = self.expression(node)?;
                Ok(if opaque { format!("sdk::rgb({v})") } else { v })
            }
            _ => Err(self.error(
                node,
                "colors must be literals or numbers; use rgb(\"#abc\") to define a palette",
            )),
        }
    }
}

#[test]
fn opaque_only() {
    for valid in ["#1aF", "#11AAff", "rgb(17, 170, 255)"] {
        assert_eq!(parse(valid), Some(0xff11aaff));
    }
    for invalid in [
        "",
        "#abcd",
        "#abcdef80",
        "#-ff",
        "#ggg",
        "rgb(0,0,256)",
        "rgb(+0,0,0)",
        "rgb(0,0,0,0)",
    ] {
        assert_eq!(parse(invalid), None);
    }
}
