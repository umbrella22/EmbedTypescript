//! TypeScript records are structural. Rust records are nominal, so adapt the
//! value at a typed boundary rather than changing the representation of its source.
use super::{field_name, property, unparenthesized, Ast, Lower, ValueKind};
use crate::Result;
use std::collections::HashMap;
use tsrs_ast::{Kind, SymbolFlags};
use tsrs_checker::{Type, TypeFlags};
use tsrs_core::P;

const EMPTY_ARRAY: &str = "sdk::Array::<core::convert::Infallible>::new()";

impl Lower<'_> {
    pub(super) fn expression_as(&mut self, node: Ast, target: P<Type>) -> Result<String> {
        let kind = self.kind(target);
        // Only the callback and direct helper arguments introduce a borrow.
        // A type annotation cannot create or extend its lifetime.
        if kind == ValueKind::Frame {
            return Err(self.error(
                node,
                "Frame cannot escape its synchronous drawing scope or be created from a Screen",
            ));
        }
        if !matches!(
            kind,
            ValueKind::Record | ValueKind::Array | ValueKind::Optional
        ) {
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
            _ if kind == ValueKind::Optional => {
                self.optional_argument(node, self.maybe(target).unwrap())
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

    // Presence is not truthiness: a null or explicitly undefined own field
    // can shadow an earlier spread. The strict SDK profile distinguishes
    // x?: T from x?: T | undefined.
    fn presence(&mut self, ty: P<Type>, record: usize, source: &str, name: &str) -> String {
        if self.records[record].presence.contains(name) {
            return format!("{source}.has_{name}");
        }
        match self.checker.get_property_of_type_exported(ty, name) {
            None => "false".into(),
            Some(s) if s.flags().contains(SymbolFlags::Optional) => {
                format!("{source}.f_{name}.is_some()")
            }
            Some(_) => "true".into(),
        }
    }

    pub(super) fn has_field(&mut self, key: Ast, object: Ast) -> Result<String> {
        let ty = self.checker.get_type_at_location(object);
        if key.kind() != Kind::StringLiteral
            || !field_name(key.text())
            || self.kind(ty) != ValueKind::Record
            || self
                .checker
                .get_property_of_type_exported(ty, key.text())
                .is_none()
        {
            return Err(self.error(
                key,
                "in requires a declared data field and a string literal",
            ));
        }
        let id = self.record(ty, object)?;
        let value = self.expression(object)?;
        let test = self.presence(ty, id, "record", key.text());
        Ok(format!("{{ let record = {value}; {test} }}"))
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
            (ValueKind::Void, ValueKind::Optional)
                if actual.flags().contains(TypeFlags::Undefined) =>
            {
                Ok(format!("{{ let _ = {value}; None }}"))
            }
            (ValueKind::Null, ValueKind::Optional) => {
                let target = self.maybe(target).unwrap();
                let none = if target.mixed() { "Some(None)" } else { "None" };
                Ok(format!("{{ let _ = {value}; {none} }}"))
            }
            (ValueKind::Optional, ValueKind::Optional) => self.project_optional(
                node,
                value,
                self.maybe(actual).unwrap(),
                self.maybe(target).unwrap(),
            ),
            (_, ValueKind::Optional) => {
                let target = self.maybe(target).unwrap();
                Ok(target.wrap(self.project(node, value, actual, target.inner)?))
            }
            (ValueKind::Record, ValueKind::Record) => {
                let from = self.record(actual, node)?;
                let to = self.record(target, node)?;
                if from == to {
                    return Ok(value);
                }
                // Evaluate the source only once, including calls with side effects.
                let mut fields = Vec::new();
                for name in self.records[to].presence.clone() {
                    let has = self.presence(actual, from, "source", &name);
                    fields.push(format!("has_{name}: {has}"));
                }
                for index in 0..self.records[to].fields.len() {
                    let name = self.records[to].fields[index].0.clone();
                    let output = self.field_type(target, &name, node)?;
                    if self.kind(output) == ValueKind::Optional
                        && self
                            .checker
                            .get_property_of_type_exported(actual, &name)
                            .is_none()
                    {
                        fields.push(format!("f_{name}: None"));
                        continue;
                    }
                    let input = self.field_type(actual, &name, node)?;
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
        let spread = node
            .properties()
            .iter()
            .any(|p| p.kind() == Kind::SpreadAssignment);
        let ty = if spread
            || node.properties().len() > self.checker.get_properties_of_type_exported(target).len()
        {
            self.checker.get_type_at_location(node)
        } else {
            target
        };
        let record = self.record(ty, node)?;
        // With spreads, evaluate each operand exactly once, even when all
        // its fields are later replaced. Only project the winning values.
        let mut prelude = String::new();
        let mut fields = HashMap::new();
        let mut keys = HashMap::<String, String>::new();
        let mut init = Vec::new();
        for (index, &prop) in node.properties().iter().enumerate() {
            if prop.kind() == Kind::SpreadAssignment {
                let input = prop.as_spread_assignment().expression();
                let from = self.checker.get_type_at_location(input);
                if self.kind(from) != ValueKind::Record {
                    return Err(self.error(prop, "spread requires a data record"));
                }
                let from_id = self.record(from, prop)?;
                let value = self.expression(input)?;
                prelude.push_str(&format!("let part{index} = {value}; "));
                for &symbol in self.checker.get_properties_of_type_exported(from) {
                    let name = symbol.name();
                    let field = self.field_type(from, name, prop)?;
                    let part = format!("part{index}");
                    let read = format!("{part}.f_{name}");
                    let has = self.presence(from, from_id, &part, name);
                    let key = format!("has{index}_{name}");
                    if symbol.flags().contains(SymbolFlags::Optional) {
                        prelude.push_str(&format!("let {key} = {has}; "));
                        let before = keys.remove(name).unwrap_or_else(|| "false".into());
                        keys.insert(name.to_owned(), format!("({key} || {before})"));
                        if let Some((prev, old)) = fields.remove(name) {
                            let output = self.field_type(ty, name, prop)?;
                            let fallback = self.project(prop, old, prev, output)?;
                            let actual =
                                self.checker.get_non_missing_type_of_symbol_exported(symbol);
                            let present = if self.maybe(actual).is_some_and(|m| m.undefined) {
                                read
                            } else {
                                Self::require_present(read)
                            };
                            let update = self.project(prop, present, actual, output)?;
                            fields.insert(
                                name.to_owned(),
                                (
                                    output,
                                    format!("if {key} {{ {update} }} else {{ {fallback} }}"),
                                ),
                            );
                            continue;
                        }
                    } else {
                        keys.insert(name.to_owned(), "true".into());
                    }
                    fields.insert(name.to_owned(), (field, read));
                }
                continue;
            }
            let name = property(prop)
                .ok_or_else(|| self.error(prop, "expected a simple named property"))?;
            keys.insert(name.to_owned(), "true".into());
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
                    let symbol = self.symbol(prop.name().unwrap())?;
                    let actual = self.checker.get_type_at_location(prop.name().unwrap());
                    let value = self.local(prop.name().unwrap(), symbol)?;
                    self.project(prop, value, actual, target)?
                }
                _ => return Err(self.error(prop, "unsupported record property")),
            };
            if spread {
                prelude.push_str(&format!("let part{index} = {value}; "));
                fields.insert(name.to_owned(), (target, format!("part{index}")));
            } else {
                // Keep ordinary field evaluations in source order.
                init.push(format!("f_{name}: {value}"));
            }
        }
        for name in &self.records[record].presence {
            let has = keys.get(name).map_or("false", String::as_str);
            init.push(format!("has_{name}: {has}"));
        }
        for index in 0..self.records[record].fields.len() {
            let name = self.records[record].fields[index].0.clone();
            if !spread
                && node
                    .properties()
                    .iter()
                    .any(|&p| property(p) == Some(name.as_str()))
            {
                continue;
            }
            let output = self.field_type(ty, &name, node)?;
            let field = match fields.remove(&name) {
                Some((input, value)) => self.project(node, value, input, output)?,
                None if self.kind(output) == ValueKind::Optional => "None".into(),
                None => return Err(self.error(node, format!("missing required field {name}"))),
            };
            init.push(format!("f_{name}: {field}"));
        }
        let value = format!("Record{record} {{ {} }}", init.join(", "));
        let value = if spread {
            format!("{{ {prelude} {value} }}")
        } else {
            value
        };
        self.project(node, value, ty, target)
    }
}
