//! Exception boundaries are Result values, not a JS exception runtime.
//! Ok(None) falls through, Ok(Some(v)) returns from the TS function and
//! Err(message) propagates a failure. A finally can override any of the three.
use super::{control::Boundary, unparenthesized, Ast, Kind, Line, Lower, Storage, ValueKind};
use crate::Result;

impl Lower<'_> {
    pub(super) fn caught_message(&mut self, node: Ast) -> Option<String> {
        let node = unparenthesized(node);
        if node.kind() != Kind::Identifier {
            return None;
        }
        let id = self.symbol(node).ok()?;
        let binding = self.bindings.get(&id)?;
        matches!(binding.storage, Storage::Caught).then(|| binding.name.clone())
    }

    pub(super) fn throw(&mut self, node: Ast) -> Result<()> {
        let error = node.as_throw_statement().expression();
        let value = if let Some(message) = self.caught_message(error) {
            format!("{message}.clone()")
        } else if error.kind() == Kind::NewExpression
            && self.global(error.as_new_expression().expression(), "Error")
            && error.arguments().len() == 1
            && self.kind_at(error.arguments()[0]) == ValueKind::Text
        {
            self.expression(error.arguments()[0])?
        } else {
            return Err(self.error(node, "throw requires new Error(string) or a caught error"));
        };
        self.line(format!("return Err({value});"));
        Ok(())
    }

    pub(super) fn try_statement(&mut self, node: Ast) -> Result<()> {
        let block = node.as_try_statement();
        let Some(cleanup) = block.finally_block() else {
            return self.try_body(node);
        };
        self.line("{");
        self.indent += 1;
        if self.screen_cleanup(cleanup) {
            // Keep the existing cancellation-safe Drop path for a screen lease.
            self.line("let _finally = sdk::Finally::new(|| {");
            self.block(cleanup)?;
            self.line("});");
            self.try_body(node)?;
        } else {
            let scope = self.completion(node, "let pending = ", |this| this.try_body(node))?;
            self.line(";");
            // This block is outside the inner scope: a return or error here
            // supersedes the pending completion, including from the catch.
            self.statement(cleanup)?;
            self.line("if let Some(value) = pending? {");
            self.emit_return("value");
            self.line("}");
            self.resume_jumps(scope);
        }
        self.indent -= 1;
        self.line("}");
        Ok(())
    }

    fn completion(
        &mut self,
        node: Ast,
        prefix: &str,
        body: impl FnOnce(&mut Self) -> Result<()>,
    ) -> Result<Boundary> {
        self.needs_return_guard = true;
        let result = self.rust_type(self.return_type.unwrap(), self.file.as_node())?;
        let (open, close) = if self.asynchronous {
            ("async {", "}.await")
        } else {
            ("(|| {", "})()")
        };
        let at = self.body.len();
        self.line(format!("{prefix}{open}"));
        let id = self.next_name;
        self.next_name += 1;
        let outer = self.catching.replace(Boundary {
            node,
            id,
            on_break: None,
            on_continue: None,
        });
        body(self)?;
        let scope = std::mem::replace(&mut self.catching, outer).unwrap();
        // Avoid even a flag in the common case. The pending jump is local
        // to this activation, so a throwing/returning finally can discard it.
        if scope.on_break.is_some() || scope.on_continue.is_some() {
            self.body.insert(
                at,
                Line::Rust(format!(
                    "{}let mut jump{id} = 0u8;",
                    "    ".repeat(self.indent)
                )),
            );
        }
        self.line(format!(
            "    #[allow(unreachable_code)] sdk::Result::<Option<{result}>>::Ok(None)"
        ));
        self.line(close);
        Ok(scope)
    }

    fn try_body(&mut self, node: Ast) -> Result<()> {
        let block = node.as_try_statement();
        let Some(handler) = block.catch_clause() else {
            return self.statement(block.try_block());
        };
        let handler = handler.as_catch_clause();
        let scope = self.completion(node, "match ", |this| this.block(block.try_block()))?;
        let error = if let Some(binding) = handler.variable_declaration() {
            let name = binding.name().unwrap();
            if name.kind() != Kind::Identifier {
                return Err(self.error(name, "catch requires a single error identifier"));
            }
            self.bind(name, Storage::Caught)?.1
        } else {
            "_".into()
        };
        self.line("{ Ok(None) => (), Ok(Some(value)) => {");
        self.emit_return("value");
        self.line(format!("}}, Err({error}) => {{"));
        self.block(handler.block())?;
        self.line("} }");
        self.resume_jumps(scope);
        Ok(())
    }

    pub(super) fn screen_cleanup(&mut self, block: Ast) -> bool {
        !block.statements().is_empty()
            && block.statements().iter().all(|&s| self.is_screen_close(s))
    }

    fn is_screen_close(&mut self, statement: Ast) -> bool {
        if statement.kind() != Kind::ExpressionStatement {
            return false;
        }
        let node = statement.as_expression_statement().expression();
        if node.kind() != Kind::CallExpression || !node.arguments().is_empty() {
            return false;
        }
        let target = node.as_call_expression().expression();
        if target.kind() != Kind::PropertyAccessExpression {
            return false;
        }
        let member = target.as_property_access_expression();
        member.name().text() == "close"
            && member.expression().kind() == Kind::Identifier
            && self.kind_at(member.expression()) == ValueKind::Screen
    }
}
