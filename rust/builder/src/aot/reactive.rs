//! Compile scalar state to lexical Rust bindings. `None` is an unknown/effectful
//! dependency, not an empty dependency list. Never skip such an expression.
use super::{unparenthesized, Ast, Kind, Lower, ModifierFlags, Storage, ValueKind};
use crate::Result;
use std::collections::BTreeSet;

pub(super) type Sources = BTreeSet<String>;
pub(super) enum Reactive {
    Signal,
    Computed(Option<Sources>),
}

pub(super) fn versions(sources: &Sources) -> String {
    let values = sources
        .iter()
        .map(|name| format!("{name}.version()"))
        .collect::<Vec<_>>();
    format!("[{}]", values.join(","))
}

impl Lower<'_> {
    pub(super) fn reactive_local(&mut self, name: Ast, init: Ast, immutable: bool) -> Result<bool> {
        let init = unparenthesized(init);
        if init.kind() != Kind::CallExpression {
            return Ok(false);
        }
        let call = init.as_call_expression();
        let callee = call.expression();
        if callee.kind() != Kind::Identifier {
            return Ok(false);
        }
        let id = self.symbol(callee)?;
        let Some(op @ ("signal" | "computed")) = self.imports.get(&id).copied() else {
            return Ok(false);
        };
        if !immutable || call.question_dot_token().is_some() {
            return Err(self.error(init, "signal and computed require direct const bindings"));
        }
        let &[arg] = call.arguments().nodes() else {
            return Err(self.error(init, "expected one argument"));
        };
        let (expr, binding) = if op == "signal" {
            let eq = match self.kind_at(arg) {
                ValueKind::Number => "sdk::reactive::same_number",
                ValueKind::Text | ValueKind::Bool => "core::cmp::PartialEq::eq",
                _ => return Err(self.error(arg, "signal requires a number, string or boolean")),
            };
            (
                format!(
                    "sdk::reactive::Signal::new({}, {eq})",
                    self.expression(arg)?
                ),
                Reactive::Signal,
            )
        } else {
            if arg.kind() != Kind::ArrowFunction
                || !arg.parameters().is_empty()
                || arg.modifier_flags().intersects(ModifierFlags::Async)
            {
                return Err(self.error(arg, "computed needs a synchronous zero-argument arrow"));
            }
            let result = self.function_result(arg);
            if !self.kind(result).scalar() {
                return Err(self.error(arg, "computed must return a scalar"));
            }
            let mut sources = Sources::new();
            let deps = self
                .dependencies(arg.body().unwrap(), &mut sources)
                .map(|()| sources);
            let read = self.closure(arg, false, None)?;
            let expr = match &deps {
                Some(s) => format!("sdk::reactive::memo(|| {}, {read})", versions(s)),
                None => read,
            };
            (expr, Reactive::Computed(deps))
        };
        let (id, local) = self.bind(name, Storage::Value)?;
        self.reactive.insert(id, binding);
        self.line(format!("let {local} = {expr};"));
        Ok(true)
    }

    pub(super) fn reactive_call(
        &mut self,
        base: Ast,
        method: &str,
        args: &[Ast],
    ) -> Result<Option<String>> {
        let base = unparenthesized(base);
        if base.kind() != Kind::Identifier {
            return Ok(None);
        }
        let id = self.symbol(base)?;
        let Some(binding) = self.reactive.get(&id) else {
            return Ok(None);
        };
        let local = self.bindings[&id].name.clone();
        Ok(Some(match (binding, method, args) {
            (Reactive::Signal, "get", []) => format!("{local}.get()"),
            (Reactive::Signal, "set", [arg]) => format!("{local}.set({})", self.expression(*arg)?),
            (Reactive::Computed(_), "get", []) => format!("{local}()?"),
            _ => return Err(self.error(base, "expected get() or writable signal.set(value)")),
        }))
    }

    // Only prove expressions with no side effects. Both conditional branches
    // contribute, so switching branches cannot lose the next invalidation.
    pub(super) fn dependencies(&mut self, node: Ast, out: &mut Sources) -> Option<()> {
        use Kind::*;
        let node = unparenthesized(node);
        match node.kind() {
            StringLiteral
            | NoSubstitutionTemplateLiteral
            | NumericLiteral
            | TrueKeyword
            | FalseKeyword => {}
            TemplateExpression => {
                for &part in node.as_template_expression().template_spans().nodes() {
                    self.dependencies(part.as_template_span().expression(), out)?;
                }
            }
            ConditionalExpression => {
                let expr = node.as_conditional_expression();
                for n in [expr.condition(), expr.when_true(), expr.when_false()] {
                    self.dependencies(n, out)?;
                }
            }
            BinaryExpression => {
                let expr = node.as_binary_expression();
                if !matches!(
                    expr.operator_token().kind(),
                    PlusToken
                        | MinusToken
                        | AsteriskToken
                        | SlashToken
                        | PercentToken
                        | BarBarToken
                        | AmpersandAmpersandToken
                        | EqualsEqualsEqualsToken
                        | ExclamationEqualsEqualsToken
                        | LessThanToken
                        | LessThanEqualsToken
                        | GreaterThanToken
                        | GreaterThanEqualsToken
                ) {
                    return None;
                }
                self.dependencies(expr.left(), out)?;
                self.dependencies(expr.right(), out)?;
            }
            PrefixUnaryExpression => {
                let expr = node.as_prefix_unary_expression();
                if !matches!(expr.operator(), ExclamationToken | MinusToken | PlusToken) {
                    return None;
                }
                self.dependencies(expr.operand(), out)?;
            }
            CallExpression => {
                let call = node.as_call_expression();
                if !call.arguments().nodes().is_empty()
                    || call.expression().kind() != PropertyAccessExpression
                {
                    return None;
                }
                let member = call.expression().as_property_access_expression();
                let base = unparenthesized(member.expression());
                if member.name().text() != "get" || base.kind() != Identifier {
                    return None;
                }
                let id = self.symbol(base).ok()?;
                match self.reactive.get(&id)? {
                    Reactive::Signal => {
                        out.insert(self.bindings[&id].name.clone());
                    }
                    Reactive::Computed(deps) => out.extend(deps.as_ref()?.iter().cloned()),
                }
            }
            _ => return None,
        }
        Some(())
    }
}
