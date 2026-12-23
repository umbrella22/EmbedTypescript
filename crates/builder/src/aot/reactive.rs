//! Compile scalar state to lexical Rust bindings. `None` is an unknown/effectful
//! dependency, not an empty dependency list. Never skip such an expression.
use super::{unparenthesized, Ast, Kind, Line, Lower, ModifierFlags, Storage, ValueKind};
use crate::Result;
use std::collections::{BTreeMap, BTreeSet, HashSet};

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Input {
    name: String,
    boolean: bool,
}
type Signals = BTreeSet<Input>;

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Guard {
    Revision(String),
    Number(String),
}

// Don't flatten level.get() and battery.get() into the same edge: only
// the former can be guarded by a stable level. Keys are unique Rust locals.
#[derive(Clone, Default)]
pub(super) struct Sources {
    direct: Signals,
    projections: BTreeMap<Guard, Signals>,
}

impl Sources {
    pub(super) fn is_empty(&self) -> bool {
        self.direct.is_empty() && self.projections.is_empty()
    }

    fn inputs(&self) -> Signals {
        let mut inputs = self.direct.clone();
        for signals in self.projections.values() {
            inputs.extend(signals.iter().cloned());
        }
        inputs
    }

    pub(super) fn guard(&self, observed: &mut HashSet<String>) -> Vec<String> {
        let mut key = versions(&self.direct);
        for (guard, inputs) in &self.projections {
            // If every possible input change already invalidates this node
            // via a bypass, another revision would never save a node build.
            if !inputs.is_subset(&self.direct) {
                match guard {
                    Guard::Revision(name) => {
                        observed.insert(name.clone());
                        key.push(format!("output_{name}.version()?"));
                    }
                    // Match same_number: signed zeros differ, all NaNs compare equal.
                    // The initial mount also forces slots with a zero key.
                    Guard::Number(name) => key.push(format!(
                        "{{ let n={name}()?; if n.is_nan() {{ f64::NAN.to_bits() }} else {{ n.to_bits() }} }}"
                    )),
                }
            }
        }
        key
    }
}

pub(super) enum Reactive {
    Signal(Input),
    Computed(Option<Sources>),
}

fn versions(sources: &Signals) -> Vec<String> {
    sources
        .iter()
        .map(|input| format!("{}.version()", input.name))
        .collect()
}

pub(super) struct Projection {
    indent: String,
    name: String,
    inputs: String,
    read: String,
    same: &'static str,
    literal_text: bool,
}

impl Projection {
    pub(super) fn emit(&self, observed: &HashSet<String>) -> String {
        let Self {
            indent,
            name,
            inputs,
            read,
            same,
            literal_text,
        } = self;
        let convert = if *literal_text {
            ".map(String::from)"
        } else {
            ""
        };
        if observed.contains(name) {
            format!(
                "{indent}let output_{name} = sdk::reactive::stable(|| {inputs}, {read}, {same});\n\
                     {indent}let {name} = || output_{name}.get(){convert};"
            )
        } else if *literal_text {
            format!(
                "{indent}let memo_{name} = sdk::reactive::memo(|| {inputs}, {read});\n\
                     {indent}let {name} = || memo_{name}(){convert};"
            )
        } else {
            format!("{indent}let {name} = sdk::reactive::memo(|| {inputs}, {read});")
        }
    }
}

fn equality(kind: ValueKind) -> Option<&'static str> {
    match kind {
        ValueKind::Number => Some("sdk::reactive::same_number"),
        ValueKind::Text | ValueKind::Bool => Some("core::cmp::PartialEq::eq"),
        _ => None,
    }
}

// Small, statically bounded output domains are candidates, not promises
// about input frequency. Only run after proving the entire body pure.
fn bounded_result(node: Ast, kind: ValueKind) -> bool {
    use Kind::*;
    let node = unparenthesized(node);
    match node.kind() {
        StringLiteral | NoSubstitutionTemplateLiteral => kind == ValueKind::Text,
        NumericLiteral => kind == ValueKind::Number,
        TrueKeyword | FalseKeyword => kind == ValueKind::Bool,
        BinaryExpression => {
            kind == ValueKind::Bool
                && matches!(
                    node.as_binary_expression().operator_token().kind(),
                    EqualsEqualsEqualsToken
                        | ExclamationEqualsEqualsToken
                        | LessThanToken
                        | LessThanEqualsToken
                        | GreaterThanToken
                        | GreaterThanEqualsToken
                )
        }
        ConditionalExpression => {
            let cond = node.as_conditional_expression();
            bounded_result(cond.when_true(), kind) && bounded_result(cond.when_false(), kind)
        }
        ReturnStatement => node
            .as_return_statement()
            .expression()
            .is_some_and(|n| bounded_result(n, kind)),
        IfStatement => {
            let branch = node.as_if_statement();
            bounded_result(branch.then_statement(), kind)
                && branch
                    .else_statement()
                    .is_none_or(|n| bounded_result(n, kind))
        }
        Block => node
            .statements()
            .iter()
            .copied()
            .all(|n| bounded_result(n, kind)),
        _ => false,
    }
}

impl Lower<'_> {
    // A bounded string result can only select string literals. Keep a
    // borrowed slice in the cache, materializing an owned String on get().
    // Only lower result leaves this way; tests use normal TS expressions.
    fn literal_returns(&mut self, node: Ast) -> Result<String> {
        use Kind::*;
        let node = unparenthesized(node);
        let (test, yes, no) = match node.kind() {
            StringLiteral | NoSubstitutionTemplateLiteral => {
                return Ok(format!("return Ok({:?});", node.text()));
            }
            ReturnStatement => {
                return self.literal_returns(node.as_return_statement().expression().unwrap())
            }
            Block => {
                let statements = node
                    .statements()
                    .iter()
                    .map(|&s| self.literal_returns(s))
                    .collect::<Result<Vec<_>>>()?;
                return Ok(statements.join("\n"));
            }
            IfStatement => {
                let branch = node.as_if_statement();
                (
                    branch.expression(),
                    branch.then_statement(),
                    branch.else_statement(),
                )
            }
            ConditionalExpression => {
                let cond = node.as_conditional_expression();
                (cond.condition(), cond.when_true(), Some(cond.when_false()))
            }
            _ => return Err(self.error(node, "expected a string literal result")),
        };
        let test = self.condition(test)?;
        let yes = self.literal_returns(yes)?;
        let mut code = format!("if {test} {{ {yes} }}");
        if let Some(other) = no {
            code.push_str(&format!(" else {{ {} }}", self.literal_returns(other)?));
        }
        Ok(code)
    }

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
        if op == "signal" {
            let kind = self.kind_at(arg);
            let eq = equality(kind)
                .ok_or_else(|| self.error(arg, "signal requires a number, string or boolean"))?;
            let value = self.expression(arg)?;
            let (id, local) = self.bind(name, Storage::Value)?;
            self.line(format!(
                "let {local} = sdk::reactive::Signal::new({value}, {eq});"
            ));
            self.reactive.insert(
                id,
                Reactive::Signal(Input {
                    name: local,
                    boolean: kind == ValueKind::Bool,
                }),
            );
            return Ok(true);
        }
        if arg.kind() != Kind::ArrowFunction
            || !arg.parameters().is_empty()
            || !arg.type_parameters().is_empty()
            || arg.modifier_flags().intersects(ModifierFlags::Async)
        {
            return Err(self.error(arg, "computed needs a synchronous zero-argument arrow"));
        }
        let result = self.function_result(arg);
        let kind = self.kind(result);
        let same =
            equality(kind).ok_or_else(|| self.error(arg, "computed must return a scalar"))?;
        let body = arg.body().unwrap();
        let mut sources = Sources::default();
        let (expr, binding) = if self.computed_dependencies(body, &mut sources).is_some() {
            let inputs = sources.inputs();
            let key = format!("[{}]", versions(&inputs).join(","));
            // Transparent derivations keep the underlying projections.
            // Don't stack a second revision on a projection-only key.
            // A single boolean input already has only two states.
            let single_bool = inputs.len() == 1 && inputs.first().unwrap().boolean;
            // For simple numeric projections, reuse the node's u64 guard slot
            // instead of retaining a second input snapshot and output revision.
            if !inputs.is_empty() && self.scalar_math(body) && self.direct_number(body) {
                let read = self.closure(arg, false, None)?;
                let (id, local) = self.bind(name, Storage::Value)?;
                let mut output = Sources::default();
                output
                    .projections
                    .insert(Guard::Number(local.clone()), inputs);
                self.reactive.insert(id, Reactive::Computed(Some(output)));
                self.line(format!("let {local} = {read};"));
                return Ok(true);
            }
            if !sources.direct.is_empty() && !single_bool && bounded_result(body, kind) {
                let literal_text = kind == ValueKind::Text;
                let read = if literal_text {
                    format!(
                        "|| -> sdk::Result<&'static str> {{ {} }}",
                        self.literal_returns(body)?
                    )
                } else {
                    self.closure(arg, false, None)?
                };
                let (id, local) = self.bind(name, Storage::Value)?;
                let mut output = Sources::default();
                output
                    .projections
                    .insert(Guard::Revision(local.clone()), inputs);
                self.reactive.insert(id, Reactive::Computed(Some(output)));
                self.body.push(Line::Projection(Box::new(Projection {
                    indent: "    ".repeat(self.indent),
                    name: local,
                    inputs: key,
                    read,
                    same,
                    literal_text,
                })));
                return Ok(true);
            }
            let read = self.closure(arg, false, None)?;
            (
                format!("sdk::reactive::memo(|| {key}, {read})"),
                Reactive::Computed(Some(sources)),
            )
        } else {
            (self.closure(arg, false, None)?, Reactive::Computed(None))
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
            (Reactive::Signal(_), "get", []) => format!("{local}.get()"),
            (Reactive::Signal(_), "set", [arg]) => {
                format!("{local}.set({})", self.expression(*arg)?)
            }
            (Reactive::Computed(_), "get", []) => format!("{local}()?"),
            _ => return Err(self.error(base, "expected get() or writable signal.set(value)")),
        }))
    }

    // A version read can execute a computation. Cold branches still contribute
    // their raw signals, but must never force an otherwise lazy get().
    fn conditional_dependencies(&mut self, node: Ast, out: &mut Sources) -> Option<()> {
        let mut branch = Sources::default();
        self.dependencies(node, &mut branch)?;
        out.direct.extend(branch.inputs());
        Some(())
    }

    fn computed_dependencies(&mut self, body: Ast, out: &mut Sources) -> Option<()> {
        if body.kind() == Kind::Block {
            self.pure_statement(body, out)?.then_some(())
        } else {
            self.dependencies(body, out)
        }
    }

    // Some(true) guarantees return; Some(false) may fall through. Unknown
    // statements invalidate the proof even when an earlier branch returns.
    fn pure_statement(&mut self, node: Ast, out: &mut Sources) -> Option<bool> {
        match node.kind() {
            Kind::ReturnStatement => {
                self.conditional_dependencies(node.as_return_statement().expression()?, out)?;
                Some(true)
            }
            Kind::IfStatement => {
                let branch = node.as_if_statement();
                self.conditional_dependencies(branch.expression(), out)?;
                let yes = self.pure_statement(branch.then_statement(), out)?;
                let no = match branch.else_statement() {
                    Some(other) => self.pure_statement(other, out)?,
                    None => false,
                };
                Some(yes && no)
            }
            Kind::Block => {
                let mut returns = false;
                for &statement in node.statements() {
                    returns |= self.pure_statement(statement, out)?;
                }
                Some(returns)
            }
            _ => None,
        }
    }

    // Match only known globals with the expected scalar signature.
    // This check alone cannot establish purity. Inspect every argument.
    fn scalar_math(&mut self, node: Ast) -> bool {
        let node = unparenthesized(node);
        if node.kind() != Kind::CallExpression {
            return false;
        }
        let call = node.as_call_expression();
        if call.question_dot_token().is_some()
            || call.expression().kind() != Kind::PropertyAccessExpression
        {
            return false;
        }
        let member = call.expression().as_property_access_expression();
        let name = member.name().text();
        let args = call.arguments().nodes();
        member.question_dot_token().is_none()
            && matches!(name, "floor" | "abs" | "min" | "max")
            && args.len() == super::calls::math_arity(name)
            && self.global(member.expression(), "Math")
            && args
                .iter()
                .all(|&arg| self.kind_at(arg) == ValueKind::Number)
    }

    // Only after dependencies() has proved purity. A guard may run on
    // every wake. Exclude strings, branches and chains of computed reads
    // so that checking a number cannot allocate or expand a dependency DAG.
    fn direct_number(&mut self, node: Ast) -> bool {
        let node = unparenthesized(node);
        if self.kind_at(node) != ValueKind::Number {
            return false;
        }
        match node.kind() {
            Kind::NumericLiteral => true,
            Kind::PrefixUnaryExpression => {
                self.direct_number(node.as_prefix_unary_expression().operand())
            }
            Kind::BinaryExpression => {
                let expr = node.as_binary_expression();
                self.direct_number(expr.left()) && self.direct_number(expr.right())
            }
            Kind::CallExpression => {
                let call = node.as_call_expression();
                let args = call.arguments().nodes();
                if !args.is_empty() {
                    // Only scalar_math calls with arguments passed the purity check.
                    return args.iter().all(|&arg| self.direct_number(arg));
                }
                let base = call
                    .expression()
                    .as_property_access_expression()
                    .expression();
                self.symbol(unparenthesized(base))
                    .is_ok_and(|id| matches!(self.reactive.get(&id), Some(Reactive::Signal(_))))
            }
            _ => false,
        }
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
                self.dependencies(expr.condition(), out)?;
                self.conditional_dependencies(expr.when_true(), out)?;
                self.conditional_dependencies(expr.when_false(), out)?;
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
                if matches!(
                    expr.operator_token().kind(),
                    BarBarToken | AmpersandAmpersandToken
                ) {
                    self.conditional_dependencies(expr.right(), out)?;
                } else {
                    self.dependencies(expr.right(), out)?;
                }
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
                if self.scalar_math(node) {
                    for &arg in call.arguments().nodes() {
                        self.dependencies(arg, out)?;
                    }
                    return Some(());
                }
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
                    Reactive::Signal(input) => {
                        out.direct.insert(input.clone());
                    }
                    Reactive::Computed(deps) => {
                        let deps = deps.as_ref()?;
                        out.direct.extend(deps.direct.iter().cloned());
                        out.projections.extend(deps.projections.clone());
                    }
                }
            }
            _ => return None,
        }
        Some(())
    }
}
