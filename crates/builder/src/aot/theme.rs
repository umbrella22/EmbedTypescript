//! JSX literals become numeric, immutable rodata. No style parser on target.
use super::{color, property, Ast, Kind, Lower};
use crate::Result;
use embedts_device::view_wire::Style;
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Theme {
    pub style: Style,
    pub gap: i32,
    pub padding: i32,
}
impl Lower<'_> {
    pub(super) fn theme(&self, node: Ast) -> Result<Theme> {
        if node.kind() != Kind::ObjectLiteralExpression {
            return Err(self.error(node, "theme requires a literal object"));
        }
        let mut theme = Theme::default();
        let mut seen = HashSet::new();
        for &prop in node.properties() {
            let Some(name) = property(prop)
                .filter(|key| prop.kind() == Kind::PropertyAssignment && seen.insert(*key))
            else {
                return Err(self.error(prop, "expected a unique literal theme property"));
            };
            let v = prop.as_property_assignment().initializer();
            let literal = || {
                if v.kind() == Kind::StringLiteral {
                    Ok(v.text())
                } else {
                    Err(self.error(v, "theme requires a string literal"))
                }
            };
            let number = || {
                (v.kind() == Kind::NumericLiteral)
                    .then(|| v.text().parse::<u16>().ok())
                    .flatten()
                    .ok_or_else(|| self.error(v, "theme requires an integer literal in 0..65535"))
            };
            match name {
                "color" | "accent" => {
                    let c = color::parse(literal()?)
                        .ok_or_else(|| self.error(v, "invalid theme color"))?;
                    if name == "color" {
                        theme.style.color = c;
                    } else {
                        theme.style.accent = c;
                    }
                }
                "font" => {
                    theme.style.font = match literal()? {
                        "body" => 1,
                        "title" => 2,
                        "heading" => 3,
                        _ => return Err(self.error(v, "invalid font token")),
                    }
                }
                "radius" => {
                    theme.style.radius = u8::try_from(number()?)
                        .ok()
                        .filter(|&n| n < 255)
                        .ok_or_else(|| self.error(v, "radius must be 0..254"))?
                }
                "gap" => theme.gap = number()?.into(),
                "padding" => theme.padding = number()?.into(),
                _ => return Err(self.error(v, "unknown theme token")),
            }
        }
        Ok(theme)
    }

    pub(super) fn pixels(&self, node: Ast) -> Result<Vec<u8>> {
        let error = || {
            self.error(
                node,
                "expected a rectangular image literal up to 32x32, e.g. '#fff #123; #123 #fff'",
            )
        };
        if node.kind() != Kind::StringLiteral {
            return Err(error());
        }
        let mut data = vec![0, 0];
        for row in node.text().split(';') {
            if data[1] >= 32 {
                return Err(error());
            }
            let mut width = 0;
            for pixel in row.split_ascii_whitespace() {
                if width >= 32 || !pixel.starts_with('#') {
                    return Err(error());
                }
                let c = color::parse(pixel).ok_or_else(error)?;
                let rgb = ((c >> 8) & 0xf800) | ((c >> 5) & 0x07e0) | ((c >> 3) & 0x1f);
                data.extend_from_slice(&(rgb as u16).to_le_bytes());
                width += 1;
            }
            if width == 0 || data[0] != 0 && data[0] != width {
                return Err(error());
            }
            data[0] = width;
            data[1] += 1;
        }
        Ok(data)
    }
}
