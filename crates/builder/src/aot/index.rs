//! Ordinary T[] indexing uses the same checked, dense-array contract as
//! at/setAt. In particular, an out-of-bounds write never grows an array.
use super::{unparenthesized, Ast, Kind, Lower, NodeFlags, ValueKind};
use crate::Result;
use tsrs_checker::Type;
use tsrs_core::P;

pub(super) fn assignment_target(node: Ast) -> Ast {
    let node = unparenthesized(node);
    if node.kind() == Kind::NonNullExpression {
        return unparenthesized(node.as_non_null_expression().expression());
    }
    node
}

impl Lower<'_> {
    // Capture the array identity and index before the RHS can mutate either.
    // Only borrow the handle here, never the contents across a callback.
    fn element_target(&mut self, node: Ast) -> Result<(String, Ast, P<Type>)> {
        let access = node.as_element_access_expression();
        let base = access.expression();
        let key = access.argument_expression();
        let ty = self.checker.get_type_at_location(base);
        if access.question_dot_token().is_some()
            || self.kind(ty) != ValueKind::Array
            || self.kind_at(key) != ValueKind::Number
        {
            return Err(self.error(node, "indexing requires a T[] array and a numeric index"));
        }
        let item = self.array_item(ty, node)?;
        if self.kind(item) == ValueKind::Optional {
            return Err(self.error(node, "indexed arrays require nonoptional elements"));
        }
        let array = match self.immutable_local(base) {
            Some(local) => local,
            None => self.expression(base)?,
        };
        Ok((array, key, item))
    }

    pub(super) fn read_element(&mut self, node: Ast, required: bool) -> Result<String> {
        if node.flags().intersects(NodeFlags::OptionalChain) {
            let access = node.as_element_access_expression();
            let base = access.expression();
            let ty = self.checker.get_type_at_location(base);
            let array = self.optional_inner(ty).unwrap_or(ty);
            let key = access.argument_expression();
            if self.kind(array) != ValueKind::Array || self.kind_at(key) != ValueKind::Number {
                return Err(self.error(node, "optional indexing requires a T[] and a number"));
            }
            let item = self.array_item(array, node)?;
            if self.kind(item) == ValueKind::Optional {
                return Err(self.error(node, "indexed arrays require nonoptional elements"));
            }
            let value = self.expression(base)?;
            let value = if let Some(shape) = self.maybe(ty) {
                shape.flatten(value)
            } else {
                value
            };
            let index = self.expression(key)?;
            let read = if ty == array {
                format!("sdk::get_at(&({value}), {index})")
            } else {
                format!("(match {value} {{ Some(a) => sdk::get_at(&a, {index}), None => None }})")
            };
            return Ok(if required || self.kind_at(node) != ValueKind::Optional {
                Self::require_present(read)
            } else {
                read
            });
        }
        let (array, key, _) = self.element_target(node)?;
        let (index, suffix) = match self.integer_index(key) {
            Some(n) => (n, "_index"),
            None => (self.expression(key)?, ""),
        };
        let target = format!("let array = &({array}); let index = {index};");
        if !required && self.kind_at(node) == ValueKind::Optional {
            Ok(format!("{{ {target} sdk::get_at{suffix}(array, index) }}"))
        } else {
            Ok(format!("{{ {target} sdk::at{suffix}(array, index)? }}"))
        }
    }

    pub(super) fn write_element(
        &mut self,
        node: Ast,
        operator: Kind,
        right: Option<Ast>,
        prefix: bool,
    ) -> Result<String> {
        use Kind::*;
        let (array, key, item) = self.element_target(node)?;
        let index = self.expression(key)?;
        let target = format!("let array = &({array}); let index = {index};");
        if operator == EqualsToken {
            let rhs = right.unwrap();
            // Preserve the expression's original value for (xs[i] = wide).y.
            let input = self.checker.get_type_at_location(rhs);
            let (value, stored) = if self.kind(input) == ValueKind::Record
                && unparenthesized(rhs).kind() != ObjectLiteralExpression
            {
                let value = self.expression(rhs)?;
                let stored = self.project(node, "assigned.clone()".into(), input, item)?;
                (value, stored)
            } else {
                (self.expression_as(rhs, item)?, "assigned.clone()".into())
            };
            return Ok(format!("{{ {target} let assigned = {value}; sdk::set_at(array, index, {stored})?; assigned }}"));
        }
        if self.kind(item) != ValueKind::Number
            || right.is_some_and(|rhs| self.kind_at(rhs) != ValueKind::Number)
        {
            return Err(self.error(node, "compound array updates require numbers"));
        }
        let rhs = match right {
            Some(rhs) => self.expression(rhs)?,
            None => "1.0_f64".into(),
        };
        let value = numeric_update(operator, "previous", &rhs);
        let result = if prefix { "assigned" } else { "previous" };
        Ok(format!("{{ {target} let previous = sdk::at(array, index)?; let assigned = {value}; sdk::set_at(array, index, assigned)?; {result} }}"))
    }
}

pub(super) fn is_update(op: Kind) -> bool {
    use Kind::*;
    matches!(
        op,
        PlusEqualsToken
            | MinusEqualsToken
            | AsteriskEqualsToken
            | SlashEqualsToken
            | PercentEqualsToken
    )
}

pub(super) fn numeric_update(op: Kind, lhs: &str, rhs: &str) -> String {
    use Kind::*;
    let token = match op {
        PlusEqualsToken | PlusPlusToken => "+",
        MinusEqualsToken | MinusMinusToken => "-",
        AsteriskEqualsToken => "*",
        SlashEqualsToken => "/",
        PercentEqualsToken => return format!("sdk::remainder({lhs}, {rhs})"),
        _ => unreachable!("unsupported numeric update"),
    };
    format!("({lhs} {token} {rhs})")
}
