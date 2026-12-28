//! Bind data patterns without reevaluating the initializer. Native handles and
//! reactive factories use dedicated paths and must not escape as record data.
use super::{field_name, Ast, Kind, Lower, Storage, ValueKind};
use crate::Result;
use tsrs_checker::{Type, TypeFlags};
use tsrs_core::P;

impl Lower<'_> {
    pub(super) fn declare_local(&mut self, name: Ast, value: String, mutable: bool) -> Result<()> {
        let storage = if !mutable {
            Storage::Value
        } else if self.kind_at(name).is_copy() {
            Storage::Cell
        } else {
            Storage::RefCell
        };
        let (_, name) = self.bind(name, storage)?;
        let value = match storage {
            Storage::Value => value,
            Storage::Caught | Storage::Action => unreachable!(),
            Storage::Cell => format!("core::cell::Cell::new({value})"),
            Storage::RefCell => format!("core::cell::RefCell::new({value})"),
        };
        self.line(format!("let {name} = {value};"));
        Ok(())
    }

    pub(super) fn declare_pattern(
        &mut self,
        name: Ast,
        ty: P<Type>,
        value: String,
        mutable: bool,
    ) -> Result<()> {
        if name.kind() == Kind::Identifier {
            let target = self.checker.get_type_at_location(name);
            let value = self.project(name, value, ty, target)?;
            return self.declare_local(name, value, mutable);
        }
        let item = match (name.kind(), self.kind(ty)) {
            (Kind::ObjectBindingPattern, ValueKind::Record) => {
                self.record(ty, name)?;
                None
            }
            (Kind::ArrayBindingPattern, ValueKind::Array) => {
                let item = self.array_item(ty, name)?;
                if self.kind(item) == ValueKind::Optional {
                    return Err(self.error(name, "destructuring needs nonoptional array elements"));
                }
                Some(item)
            }
            _ => return Err(self.error(name, "destructuring requires a data record or T[] array")),
        };
        let tmp = format!("pattern{}", self.next_name);
        self.next_name += 1;
        self.line(format!("let {tmp} = {value};"));
        for (index, &element) in name
            .as_binding_pattern()
            .elements()
            .nodes()
            .iter()
            .enumerate()
        {
            let field = element.as_binding_element();
            if field.dot_dot_dot_token().is_some() {
                return Err(self.error(element, "rest bindings are unsupported in destructuring"));
            }
            // The TS frontend represents an elision in [x, , z] as a
            // binding with no name; its slot still counts towards the index.
            let Some(binding) = field.name() else {
                if item.is_some() {
                    continue;
                }
                return Err(self.error(element, "missing record binding"));
            };
            let (input, read) = if let Some(item) = item {
                // A missing element participates in the same defaulting rule as an absent field.
                let optional = self
                    .checker
                    .get_nullable_type_exported(item, TypeFlags::Undefined);
                (optional, format!("sdk::get_at(&{tmp}, {index}.0_f64)"))
            } else {
                let key = field.property_name().unwrap_or(binding);
                if key.kind() != Kind::Identifier || !field_name(key.text()) {
                    return Err(self.error(key, "record patterns require simple field names"));
                }
                let input = self.field_type(ty, key.text(), element)?;
                let mut read = format!("{tmp}.f_{}", key.text());
                if !self.kind(input).is_copy() {
                    // The same field can be extracted twice with different aliases.
                    read.push_str(".clone()");
                }
                (input, read)
            };
            self.bind_element(binding, field.initializer(), input, read, mutable)?;
        }
        Ok(())
    }

    // TS infers a tuple for const [x, y] = [f(), g()]. No array escapes:
    // evaluate even skipped slots before running any binding defaults.
    pub(super) fn literal_pattern(&mut self, name: Ast, literal: Ast, mutable: bool) -> Result<()> {
        let mut slots = Vec::new();
        for &expr in literal.elements() {
            if matches!(expr.kind(), Kind::SpreadElement | Kind::OmittedExpression) {
                return Err(self.error(expr, "literal destructuring requires dense fixed slots"));
            }
            let ty = self.checker.get_type_at_location(expr);
            let value = self.expression(expr)?;
            let tmp = format!("slot{}", self.next_name);
            self.next_name += 1;
            self.line(format!("let {tmp} = {value};"));
            slots.push((ty, tmp));
        }
        for (index, &element) in name
            .as_binding_pattern()
            .elements()
            .nodes()
            .iter()
            .enumerate()
        {
            let field = element.as_binding_element();
            if field.dot_dot_dot_token().is_some() {
                return Err(self.error(element, "rest bindings are unsupported in destructuring"));
            }
            let Some(binding) = field.name() else {
                continue;
            };
            let (input, read) = slots
                .get(index)
                .ok_or_else(|| self.error(element, "missing literal slot"))?;
            self.bind_element(binding, field.initializer(), *input, read.clone(), mutable)?;
        }
        Ok(())
    }

    fn bind_element(
        &mut self,
        binding: Ast,
        init: Option<Ast>,
        input: P<Type>,
        read: String,
        mutable: bool,
    ) -> Result<()> {
        if let Some(init) = init {
            if let Some(shape) = self.maybe(input).filter(|m| m.undefined) {
                // Defaults fire for undefined, not for null.
                let inner = if shape.null {
                    self.checker
                        .get_nullable_type_exported(shape.inner, TypeFlags::Null)
                } else {
                    shape.inner
                };
                let fallback = self.expression_as(init, inner)?;
                let value = format!("match {read} {{ Some(v) => v, None => {fallback} }}");
                return self.declare_pattern(binding, inner, value, mutable);
            }
            if input.flags().contains(TypeFlags::Undefined) {
                let ty = self.checker.get_type_at_location(init);
                let fallback = self.expression(init)?;
                return self.declare_pattern(binding, ty, fallback, mutable);
            }
        }
        self.declare_pattern(binding, input, read, mutable)
    }

    // A defaulted local parameter uses Option only at the call boundary. Do
    // not evaluate defaults in the caller: later arguments may have effects.
    pub(super) fn local_arguments(
        &mut self,
        call: Ast,
        declaration: Ast,
        args: &[Ast],
    ) -> Result<String> {
        if let Some(&arg) = args.iter().find(|arg| arg.kind() == Kind::SpreadElement) {
            return Err(self.error(arg, "spread arguments are unsupported in calls"));
        }
        let mut values = Vec::new();
        let parameters = declaration.parameters();
        let mut consumed = 0;
        for &param in parameters {
            let p = param.as_parameter_declaration();
            let target = self.checker.get_type_at_location(p.name());
            if p.dot_dot_dot_token().is_some() {
                let item = self.array_item(target, param)?;
                let ty = self.rust_type(item, param)?;
                let mut packed = format!("{{ let rest = sdk::Array::<{ty}>::new(); ");
                for &arg in &args[consumed..] {
                    let value = self.expression_as(arg, item)?;
                    packed.push_str(&format!("rest.push({value}); "));
                }
                packed.push_str("rest }");
                values.push(packed);
                consumed = args.len();
                continue;
            }
            let defaulted = p.initializer().is_some();
            let Some(&arg) = args.get(consumed) else {
                if !defaulted && p.question_token().is_none() {
                    return Err(self.error(call, "missing required argument"));
                }
                values.push("None".into());
                continue;
            };
            consumed += 1;
            if self.kind(target) == ValueKind::Frame {
                if !self.drawing || self.kind_at(arg) != ValueKind::Frame {
                    return Err(self.error(
                        arg,
                        "pass the current Frame directly inside its drawing scope",
                    ));
                }
                values.push(
                    self.immutable_local(arg)
                        .ok_or_else(|| self.error(arg, "pass the current Frame directly"))?,
                );
                continue;
            }
            values.push(if defaulted {
                let boundary = self
                    .checker
                    .get_nullable_type_exported(target, TypeFlags::Undefined);
                self.expression_as(arg, boundary)?
            } else {
                self.expression_as(arg, target)?
            });
        }
        if consumed != args.len() {
            return Err(self.error(call, "unexpected extra argument"));
        }
        Ok(values.join(", "))
    }
}
