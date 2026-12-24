//! Lower structured TS control flow. Rust labels keep a switch break distinct
//! from a continue targeting a surrounding loop, without a runtime dispatcher.
use super::{Ast, Kind, Lower, NodeFlags, ValueKind};
use crate::Result;

// A Rust closure/async block cannot jump to an enclosing Rust loop. There
// is only one possible external destination of each kind for unlabelled TS
// jumps. Track just those actually used, then resume outside the closure.
pub(super) struct Boundary {
    pub(super) node: Ast,
    pub(super) id: usize,
    pub(super) on_break: Option<Ast>,
    pub(super) on_continue: Option<Ast>,
}

impl Lower<'_> {
    pub(super) fn jump(&mut self, node: Ast) -> Result<()> {
        use Kind::*;
        let is_break = node.kind() == BreakStatement;
        let mut parent = node.parent();
        while let Some(scope) = parent {
            if matches!(scope.kind(), WhileStatement | ForStatement | ForOfStatement)
                || (is_break && scope.kind() == SwitchStatement)
            {
                self.emit_jump(scope, is_break);
                return Ok(());
            }
            parent = scope.parent();
        }
        Err(self.error(node, "missing jump target"))
    }

    fn emit_jump(&mut self, target: Ast, is_break: bool) {
        if let Some(scope) = &mut self.catching {
            if target.pos() <= scope.node.pos() && target.end() >= scope.node.end() {
                let id = scope.id;
                let flag = if is_break {
                    scope.on_break = Some(target);
                    1
                } else {
                    scope.on_continue = Some(target);
                    2
                };
                self.line(format!("jump{id} = {flag}; return Ok(None);"));
                return;
            }
        }
        let jump = if is_break { "break" } else { "continue" };
        self.line(format!("{jump} 'ts{};", target.pos()));
    }

    pub(super) fn resume_jumps(&mut self, scope: Boundary) {
        for (flag, target) in [(1, scope.on_break), (2, scope.on_continue)] {
            if let Some(target) = target {
                self.line(format!("if jump{} == {flag} {{", scope.id));
                self.emit_jump(target, flag == 1);
                self.line("}");
            }
        }
    }

    pub(super) fn for_loop(&mut self, node: Ast) -> Result<()> {
        if self.integer_loop(node)? {
            return Ok(());
        }
        let expr = node.as_for_statement();
        self.line("{");
        self.indent += 1;
        if let Some(init) = expr.initializer() {
            if init.kind() == Kind::VariableDeclarationList {
                self.variables(init)?;
            } else {
                let value = self.expression(init)?;
                self.line(format!("let _ = {value};"));
            }
        }
        if expr.incrementor().is_some() {
            self.line("let mut first = true;");
        }
        self.line(format!(
            "#[allow(unused_labels)] 'ts{}: loop {{",
            node.pos()
        ));
        self.indent += 1;
        // A continue must still execute the update before testing the condition.
        if let Some(step) = expr.incrementor() {
            let step = self.expression(step)?;
            self.line(format!(
                "if first {{ first = false; }} else {{ let _ = {step}; }}"
            ));
        }
        if let Some(test) = expr.condition() {
            let test = self.condition(test)?;
            self.line(format!("if !({test}) {{ break; }}"));
        }
        self.indent -= 1;
        self.block(expr.statement())?;
        self.line("}");
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    pub(super) fn for_of(&mut self, node: Ast) -> Result<()> {
        let expr = node.as_for_in_or_of_statement();
        let init = expr.initializer();
        if expr.await_modifier().is_some()
            || init.kind() != Kind::VariableDeclarationList
            || !init.flags().intersects(NodeFlags::Const | NodeFlags::Let)
            || init.flags().intersects(NodeFlags::Using)
            || self.kind_at(expr.expression()) != ValueKind::Array
        {
            return Err(self.error(
                node,
                "for-of requires a const or let binding over a T[] array",
            ));
        }
        let declarations = init.as_variable_declaration_list().declarations();
        let [declaration] = declarations.nodes() else {
            return Err(self.error(node, "for-of requires exactly one binding"));
        };
        let value = self.expression(expr.expression())?;
        let array = self.checker.get_type_at_location(expr.expression());
        let item = self.array_item(array, node)?;
        let name = declaration.name().unwrap();
        self.line(format!(
            "#[allow(unused_labels)] 'ts{}: for item in ({value}).iter() {{",
            node.pos()
        ));
        self.indent += 1;
        self.declare_pattern(
            name,
            item,
            "item".into(),
            init.flags().contains(NodeFlags::Let),
        )?;
        self.indent -= 1;
        self.block(expr.statement())?;
        self.line("}");
        Ok(())
    }

    pub(super) fn switch(&mut self, node: Ast) -> Result<()> {
        let switch = node.as_switch_statement();
        let subject = switch.expression();
        let kind = self.kind_at(subject);
        if !kind.scalar() {
            return Err(self.error(subject, "switch requires a number, string or boolean"));
        }
        let clauses = switch.case_block().as_case_block().clauses();
        let value = self.expression(subject)?;
        self.needs_return_guard = true;
        self.line(format!("#[allow(unused_labels)] 'ts{}: {{", node.pos()));
        self.indent += 1;
        self.line(format!("let subject = {value};"));
        // Search lazily in source order. An intervening default is selected
        // only after *all* case tests fail. Fallthrough never retests a case.
        let mut fallback = clauses.nodes().len();
        self.line("#[allow(unused_labels)] let start = 'select: {");
        self.indent += 1;
        for (i, &clause) in clauses.nodes().iter().enumerate() {
            if clause.kind() == Kind::DefaultClause {
                fallback = i;
                continue;
            }
            let test = clause.as_case_clause().expression();
            if self.kind_at(test) != kind {
                return Err(self.error(test, "case must match the switch scalar type"));
            }
            let test = self.expression(test)?;
            self.line(format!(
                "if subject == {test} {{ break 'select {i}usize; }}"
            ));
        }
        self.line(format!("{fallback}usize"));
        self.indent -= 1;
        self.line("};");
        for (i, &clause) in clauses.nodes().iter().enumerate() {
            self.line(format!("if start <= {i}usize {{"));
            self.indent += 1;
            for &statement in clause.statements() {
                // TS has one shared case scope. Don't miscompile a binding
                // visible in a later arm into a branch-local Rust variable.
                if matches!(
                    statement.kind(),
                    Kind::VariableStatement | Kind::FunctionDeclaration
                ) {
                    return Err(self.error(statement, "wrap declarations in a case in { ... }"));
                }
                self.statement(statement)?;
            }
            self.indent -= 1;
            self.line("}");
        }
        self.indent -= 1;
        self.line("}");
        Ok(())
    }
}
