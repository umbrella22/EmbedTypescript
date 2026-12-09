use super::{unparenthesized, Ast, Lower, ValueKind};
use crate::Result;
use std::path::Path;
use tsrs_ast::{self as ast, Kind};
use tsrs_checker::Type;
use tsrs_core::P;

impl Lower<'_> {
    pub(super) fn numeric_kind(&self, ty: P<Type>) -> Option<ValueKind> {
        let declaration = self.workspace.numeric_declaration.as_deref()?;
        let symbol = ty.symbol()?;
        if !symbol.declarations().iter().any(|&node| {
            ast::get_source_file_of_node(node)
                .is_some_and(|file| Path::new(file.file_name()) == declaration)
        }) {
            return None;
        }
        match symbol.name() {
            "F32" => Some(ValueKind::F32),
            "U32" => Some(ValueKind::U32),
            "F32Buffer" => Some(ValueKind::F32Buffer),
            _ => None,
        }
    }

    pub(super) fn numeric_constructor(
        &mut self,
        node: Ast,
        name: &str,
        args: &[Ast],
    ) -> Result<String> {
        let [arg] = *args else {
            return Err(self.error(node, "numeric constructor requires one argument"));
        };
        let literal = unparenthesized(arg);
        if name == "u32" && literal.kind() == Kind::NumericLiteral {
            if let Ok(value) = literal.text().parse::<u32>() {
                return Ok(format!("{value}_u32"));
            }
        }
        let value = self.expression(arg)?;
        Ok(match name {
            "f32" => format!("(({value}) as f32)"),
            "u32" => format!("sdk::u32_value({value})?"),
            "f32Buffer" => format!("sdk::Array::<f32>::with_capacity({value})?"),
            _ => unreachable!(),
        })
    }

    pub(super) fn numeric_method(
        &mut self,
        node: Ast,
        namespace: &str,
        name: &str,
        args: &[Ast],
    ) -> Result<String> {
        let args = self.arguments(args)?;
        Ok(match (namespace, name, args.as_slice()) {
            ("f32" | "u32", "toNumber", [value]) => format!("f64::from({value})"),
            ("f32", "fromU32", [value]) => format!("(({value}) as f32)"),
            ("f32", name @ ("add" | "sub" | "mul" | "div"), [left, right]) => {
                let operator = match name {
                    "add" => "+",
                    "sub" => "-",
                    "mul" => "*",
                    _ => "/",
                };
                format!("({left} {operator} {right})")
            }
            ("f32", "max", [left, right]) => format!("({left}).max({right})"),
            ("u32", "add", [left, right]) => {
                format!("({left}).checked_add({right}).ok_or(\"u32 addition overflow\")?")
            }
            ("u32", "sub", [left, right]) => {
                format!("({left}).checked_sub({right}).ok_or(\"u32 subtraction underflow\")?")
            }
            ("u32", "saturatingSub", [left, right]) => format!("({left}).saturating_sub({right})"),
            ("u32", "min", [left, right]) => format!("({left}).min({right})"),
            ("u32", "lt", [left, right]) => format!("({left} < {right})"),
            ("u32", "le", [left, right]) => format!("({left} <= {right})"),
            _ => {
                return Err(self.error(
                    node,
                    format!("unsupported numeric operation {namespace}.{name}"),
                ))
            }
        })
    }

    pub(super) fn buffer_receiver(&mut self, node: Ast) -> Result<String> {
        match self.immutable_local(node) {
            Some(local) => Ok(local),
            None => self.expression(node),
        }
    }

    pub(super) fn buffer_call(
        &mut self,
        node: Ast,
        base: Ast,
        name: &str,
        args: &[Ast],
    ) -> Result<String> {
        let function = match (name, args.len()) {
            ("get", 1) => "get_u32",
            ("set", 2) => "set_u32",
            ("push", 1) => "push_f32",
            _ => return Err(self.error(node, format!("unsupported f32 buffer operation {name}"))),
        };
        let buffer = self.buffer_receiver(base)?;
        let values = self.arguments(args)?.join(", ");
        Ok(format!("({buffer}).{function}({values})?"))
    }
}
