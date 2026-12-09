use super::{Ast, Lower, ValueKind};
use crate::{workspace::RustModule, Result};
use std::{fmt::Write, path::Path};
use tsrs_ast::{self as ast, Kind, Symbol};
use tsrs_checker::{SignatureKind, Type, TypeFlags};
use tsrs_core::P;

pub(super) struct RustFunction {
    path: String,
    inputs: Vec<ValueKind>,
    output: ValueKind,
}

impl Lower<'_> {
    pub(super) fn rust_imports(
        &mut self,
        specifier: &str,
        bindings: Ast,
        type_only: bool,
    ) -> Result<()> {
        for &item in bindings.elements() {
            if type_only || item.is_type_only() {
                continue;
            }
            let item = item.as_import_specifier();
            let name = item.property_name().unwrap_or(item.name());
            let module = &self.workspace.rust_modules[specifier];
            let function = self.rust_function(item.name(), name.text(), module)?;
            let symbol = self.symbol(item.name())?;
            self.rust_imports.insert(symbol, function);
            self.used_rust_modules.insert(specifier.to_owned());
        }
        Ok(())
    }

    fn rust_function(
        &mut self,
        name: Ast,
        export: &str,
        module: &RustModule,
    ) -> Result<RustFunction> {
        if matches!(export, "_" | "self" | "Self" | "super" | "crate")
            || !export.bytes().enumerate().all(|(index, byte)| {
                byte == b'_' || byte.is_ascii_alphabetic() || (index != 0 && byte.is_ascii_digit())
            })
        {
            return Err(self.error(name, "Rust export must be a Rust function name"));
        }
        let ty = self.checker.get_type_at_location(name);
        let signatures = self
            .checker
            .get_signatures_of_type_exported(ty, SignatureKind::Call);
        let [signature] = signatures else {
            return Err(self.error(name, "Rust import requires one function signature"));
        };
        let declaration = signature
            .declaration()
            .filter(|node| node.kind() == Kind::FunctionDeclaration)
            .filter(|&node| {
                ast::get_source_file_of_node(node)
                    .is_some_and(|file| Path::new(file.file_name()) == module.declarations)
            })
            .ok_or_else(|| {
                self.error(
                    name,
                    "Rust import requires a declared function in its .d.ts",
                )
            })?;
        if !declaration.type_parameters().is_empty()
            || declaration.parameters().len() != signature.parameters().len()
            || declaration.parameters().iter().any(|parameter| {
                let declaration = parameter.as_parameter_declaration();
                declaration.dot_dot_dot_token().is_some()
                    || declaration.initializer().is_some()
                    || parameter.postfix_token().is_some()
            })
        {
            return Err(self.error(
                name,
                "Rust imports require non-generic functions with required parameters",
            ));
        }
        let mut inputs = Vec::new();
        for &parameter in signature.parameters() {
            let ty = self.checker.get_type_of_symbol_exported(parameter);
            inputs.push(self.rust_parameter_kind(name, ty, false)?);
        }
        let output = self
            .checker
            .get_return_type_of_signature_exported(*signature);
        let output = self.rust_parameter_kind(name, output, true)?;
        Ok(RustFunction {
            path: format!("::{}::r#{export}", module.alias),
            inputs,
            output,
        })
    }

    fn rust_parameter_kind(&mut self, name: Ast, ty: P<Type>, output: bool) -> Result<ValueKind> {
        let kind = self.kind(ty);
        let exact = match kind {
            ValueKind::Number => ty.flags().intersects(TypeFlags::Number),
            ValueKind::Bool => ty.flags().intersects(TypeFlags::Boolean),
            ValueKind::Text => !output && ty.flags().intersects(TypeFlags::String),
            ValueKind::Void => output && ty.flags().intersects(TypeFlags::Void),
            ValueKind::Array => self
                .array_item(ty, name)?
                .flags()
                .intersects(TypeFlags::Number),
            ValueKind::F32 | ValueKind::U32 | ValueKind::F32Buffer => true,
            _ => false,
        };
        if !exact {
            let label = self.checker.type_to_string_exported(ty);
            return Err(self.error(name, format!("unsupported Rust function type {label}")));
        }
        Ok(kind)
    }

    pub(super) fn rust_call(
        &mut self,
        node: Ast,
        symbol: P<Symbol>,
        args: &[Ast],
    ) -> Result<String> {
        let values = self.arguments(args)?;
        let function = &self.rust_imports[&symbol];
        if values.len() != function.inputs.len() {
            return Err(self.error(
                node,
                "Rust import called with the wrong number of arguments",
            ));
        }
        let inputs: Vec<_> = function
            .inputs
            .iter()
            .map(|&kind| rust_type(kind, false))
            .collect();
        let output = rust_type(function.output, true);
        let mut block = String::from("{ ");
        let mut call_args = Vec::new();
        for (index, (value, kind)) in values.iter().zip(&function.inputs).enumerate() {
            write!(block, "let arg{index} = {value}; ").unwrap();
            call_args.push(match kind {
                ValueKind::Array | ValueKind::F32Buffer => format!("&arg{index}.borrow_slice()"),
                ValueKind::Text => format!("&arg{index}"),
                _ => format!("arg{index}"),
            });
        }
        // Borrow each input only after evaluating all arguments. The Rust
        // signature also prevents an algorithm from storing a borrowed slice.
        write!(
            block,
            "let algorithm: fn({}) -> core::result::Result<{output}, &'static str> = {}; ",
            inputs.join(", "),
            function.path
        )
        .unwrap();
        let call = format!("algorithm({})?", call_args.join(", "));
        if matches!(function.output, ValueKind::Array | ValueKind::F32Buffer) {
            write!(block, "sdk::Array::from_vec({call})").unwrap();
        } else {
            block.push_str(&call);
        }
        block.push_str(" }");
        Ok(block)
    }
}

fn rust_type(kind: ValueKind, output: bool) -> &'static str {
    match kind {
        ValueKind::Number => "f64",
        ValueKind::F32 => "f32",
        ValueKind::U32 => "u32",
        ValueKind::Bool => "bool",
        ValueKind::Text => "&str",
        ValueKind::Void => "()",
        ValueKind::Array if output => "alloc::vec::Vec<f64>",
        ValueKind::Array => "&[f64]",
        ValueKind::F32Buffer if output => "alloc::vec::Vec<f32>",
        ValueKind::F32Buffer => "&[f32]",
        _ => unreachable!(),
    }
}
