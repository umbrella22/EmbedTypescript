//! TypeScript records are structural. Rust records are nominal, so adapt the
//! value at a typed boundary rather than changing the representation of its source.
use super::{property, unparenthesized, Ast, Lower, ValueKind};
use crate::Result;
use tsrs_ast::Kind;
use tsrs_checker::{Type, TypeFlags};
use tsrs_core::P;

const EMPTY_ARRAY: &str = "sdk::Array::<core::convert::Infallible>::new()";

impl Lower<'_> {
    pub(super) fn expression_as(&mut self, node: Ast, target: P<Type>) -> Result<String> {
        let kind = self.kind(target);
        if !matches!(kind, ValueKind::Record | ValueKind::Array) {
            return self.expression(node);
        }
        let node = unparenthesized(node);
        match node.kind() {
            Kind::ConditionalExpression => {
                let expr = node.as_conditional_expression();
                let condition = self.condition(expr.condition())?;
                let yes = self.expression_as(expr.when_true(), target)?;
                let no = self.expression_as(expr.when_false(), target)?;
                Ok(format!("(if {condition} {{ {yes} }} else {{ {no} }})"))
            }
            Kind::ArrayLiteralExpression if kind == ValueKind::Array => self.array(node, target),
            Kind::CallExpression if kind == ValueKind::Array => self.array_call(node, target),
            Kind::ObjectLiteralExpression if kind == ValueKind::Record => self.object(node, target),
            _ => {
                let actual = self.checker.get_type_at_location(node);
                let value = self.expression(node)?;
                self.project(node, value, actual, target)
            }
        }
    }

    pub(super) fn field_type(&mut self, ty: P<Type>, name: &str, node: Ast) -> Result<P<Type>> {
        self.checker
            .get_type_of_property_of_type_exported(ty, name)
            .ok_or_else(|| self.error(node, format!("cannot resolve field {name}")))
    }

    pub(super) fn project(
        &mut self,
        node: Ast,
        value: String,
        actual: P<Type>,
        target: P<Type>,
    ) -> Result<String> {
        if actual == target {
            return Ok(value);
        }
        match (self.kind(actual), self.kind(target)) {
            (ValueKind::Record, ValueKind::Record) => {
                let from = self.record(actual, node)?;
                let to = self.record(target, node)?;
                if from == to {
                    return Ok(value);
                }
                // Evaluate the source only once, including calls with side effects.
                let mut fields = Vec::new();
                for index in 0..self.records[to].fields.len() {
                    let name = self.records[to].fields[index].0.clone();
                    let input = self.field_type(actual, &name, node)?;
                    let output = self.field_type(target, &name, node)?;
                    let field = self.project(node, format!("source.f_{name}"), input, output)?;
                    fields.push(format!("f_{name}: {field}"));
                }
                Ok(format!(
                    "{{ let source = {value}; Record{to} {{ {} }} }}",
                    fields.join(", ")
                ))
            }
            (ValueKind::Array, ValueKind::Array) => {
                // Projecting an existing array by copying would break JS aliasing.
                if self.rust_type(actual, node)? != self.rust_type(target, node)? {
                    return Err(self.error(
                        node,
                        "cannot change the element representation of a shared array",
                    ));
                }
                Ok(value)
            }
            (from, to) if from == to => Ok(value),
            _ => Err(self.error(node, "incompatible native value representations")),
        }
    }

    // With no annotation TS gives an evolving array no initial item type.
    // If it is unused or only its length is read, Rust will never receive an
    // inference constraint. Otherwise let later writes infer its item type.
    pub(super) fn evolving_array(&mut self, name: Ast, scope: Ast) -> Result<String> {
        let symbol = self.symbol(name)?;
        let mut pending = vec![scope];
        while let Some(node) = pending.pop() {
            if node.kind() == Kind::Identifier
                && node != name
                && node.text() == name.text()
                && self.checker.get_symbol_at_location_exported(node) == Some(symbol)
            {
                let mut receiver = node;
                while let Some(parent) = receiver
                    .parent()
                    .filter(|p| p.kind() == Kind::ParenthesizedExpression)
                {
                    receiver = parent;
                }
                if !receiver.parent().is_some_and(|p| {
                    p.kind() == Kind::PropertyAccessExpression
                        && p.as_property_access_expression().name().text() == "length"
                }) {
                    return Ok("sdk::Array::new()".into());
                }
            }
            node.for_each_child(&mut |child| {
                pending.push(child);
                false
            });
        }
        Ok(EMPTY_ARRAY.into())
    }

    pub(super) fn array(&mut self, node: Ast, ty: P<Type>) -> Result<String> {
        let item = self.array_item(ty, node)?;
        if node.elements().is_empty() && item.flags().contains(TypeFlags::Never) {
            return Ok(EMPTY_ARRAY.into());
        }
        let item_type = self.rust_type(item, node)?;
        if node.elements().is_empty() {
            return Ok(format!("sdk::Array::<{item_type}>::new()"));
        }
        let mut values = format!("{{ let array = sdk::Array::<{item_type}>::new(); ");
        for &element in node.elements() {
            if element.kind() == Kind::SpreadElement {
                let value = self.expression_as(element.as_spread_element().expression(), ty)?;
                values.push_str(&format!("array.extend({value}); "));
            } else {
                let value = self.expression_as(element, item)?;
                values.push_str(&format!("array.push({value}); "));
            }
        }
        values.push_str("array }");
        Ok(values)
    }

    pub(super) fn object(&mut self, node: Ast, target: P<Type>) -> Result<String> {
        // A mapper may return a wider literal. Evaluate even discarded fields
        // in source order before projecting the result.
        let ty = if node.properties().len()
            > self.checker.get_properties_of_type_exported(target).len()
        {
            self.checker.get_type_at_location(node)
        } else {
            target
        };
        let record = self.record(ty, node)?;
        let mut fields = Vec::new();
        for &prop in node.properties() {
            let name = property(prop)
                .ok_or_else(|| self.error(prop, "expected a simple named property"))?;
            let target = self.field_type(ty, name, prop)?;
            let value = match prop.kind() {
                Kind::PropertyAssignment => {
                    self.expression_as(prop.as_property_assignment().initializer(), target)?
                }
                Kind::ShorthandPropertyAssignment
                    if prop
                        .as_shorthand_property_assignment()
                        .object_assignment_initializer()
                        .is_none() =>
                {
                    let symbol = self
                        .checker
                        .get_shorthand_assignment_value_symbol(Some(prop))
                        .ok_or_else(|| self.error(prop, "cannot resolve shorthand property"))?;
                    let actual = self.checker.get_type_of_symbol_exported(symbol);
                    let value = self.local(prop.name().unwrap(), symbol)?;
                    self.project(prop, value, actual, target)?
                }
                _ => return Err(self.error(prop, "unsupported record property")),
            };
            fields.push(format!("f_{name}: {value}"));
        }
        let value = format!("Record{record} {{ {} }}", fields.join(", "));
        self.project(node, value, ty, target)
    }
}
