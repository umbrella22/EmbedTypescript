//! Keep the two JS sentinels distinct. One possible sentinel needs one Option;
//! only a three-way union needs Option<Option<T>> (None = undefined).
use super::{field_name, unparenthesized, Ast, Kind, Lower, ValueKind};
use crate::Result;
use tsrs_checker::{Type, TypeFlags};
use tsrs_core::P;

#[derive(Clone, Copy)]
pub(super) struct Maybe {
    pub inner: P<Type>,
    pub null: bool,
    pub undefined: bool,
}

impl Maybe {
    pub fn mixed(self) -> bool {
        self.null && self.undefined
    }
    pub fn wrap(self, value: String) -> String {
        if self.mixed() {
            format!("Some(Some({value}))")
        } else {
            format!("Some({value})")
        }
    }
    pub fn flatten(self, value: String) -> String {
        if self.mixed() {
            format!("({value}).flatten()")
        } else {
            value
        }
    }
    pub fn native(self, inner: &str) -> String {
        if self.mixed() {
            format!("Option<Option<{inner}>>")
        } else {
            format!("Option<{inner}>")
        }
    }
}

impl Lower<'_> {
    pub(super) fn maybe(&self, ty: P<Type>) -> Option<Maybe> {
        if !ty.flags().contains(TypeFlags::Union) {
            return None;
        }
        let has = |flag| ty.types().iter().any(|t| t.flags().contains(flag));
        let null = has(TypeFlags::Null);
        let undefined = has(TypeFlags::Undefined);
        if !null && !undefined {
            return None;
        }
        let mut members = ty
            .types()
            .iter()
            .copied()
            .filter(|t| !t.flags().intersects(TypeFlags::Undefined | TypeFlags::Null));
        let inner = members.next()?;
        let kind = self.kind(inner);
        if kind.scalar() && members.all(|t| self.kind(t) == kind)
            || matches!(kind, ValueKind::Record | ValueKind::Array) && members.next().is_none()
        {
            Some(Maybe {
                inner,
                null,
                undefined,
            })
        } else {
            None
        }
    }

    pub(super) fn optional_inner(&self, ty: P<Type>) -> Option<P<Type>> {
        self.maybe(ty).map(|m| m.inner)
    }

    pub(super) fn undefined_literal(&mut self, node: Ast) -> bool {
        let node = unparenthesized(node);
        node.kind() == Kind::Identifier
            && node.text() == "undefined"
            && self.checker.get_symbol_at_location_exported(node)
                == Some(self.checker.get_undefined_symbol())
    }

    // A call may have changed a captured let after TS last narrowed it.
    pub(super) fn optional_operand(&mut self, node: Ast) -> Result<Option<(Maybe, String)>> {
        let node = unparenthesized(node);
        if node.kind() == Kind::Identifier {
            let symbol = self.symbol(node)?;
            let declared = self.checker.get_type_of_symbol_exported(symbol);
            if let Some(shape) = self.maybe(declared) {
                return Ok(Some((shape, self.local_value(node, symbol)?)));
            }
        }
        let ty = self.checker.get_type_at_location(node);
        if let Some(shape) = self.maybe(ty) {
            return Ok(Some((shape, self.expression(node)?)));
        }
        Ok(None)
    }

    pub(super) fn optional_argument(&mut self, node: Ast, target: Maybe) -> Result<String> {
        let actual = self.checker.get_type_at_location(node);
        if let Some((input, value)) = self.optional_operand(node)? {
            // A guard may have removed one of the two tags.
            if (input.null && !target.null) || (input.undefined && !target.undefined) {
                let value = self.expression(node)?;
                let ty = self.checker.get_nullable_type_exported(
                    target.inner,
                    if target.null {
                        TypeFlags::Null
                    } else {
                        TypeFlags::Undefined
                    },
                );
                return self.project(node, value, actual, ty);
            }
            return self.project_optional(node, value, input, target);
        }
        if actual
            .flags()
            .intersects(TypeFlags::Undefined | TypeFlags::Null)
        {
            let ty = self.rust_type(target.inner, node)?;
            let missing = if target.mixed() && actual.flags().contains(TypeFlags::Null) {
                format!("Some(Option::<{ty}>::None)")
            } else {
                format!("<{}>::None", target.native(&ty))
            };
            if self.undefined_literal(node) || node.kind() == Kind::NullKeyword {
                return Ok(missing);
            }
            let effect = self.expression(node)?;
            return Ok(format!("{{ let _ = {effect}; {missing} }}"));
        }
        Ok(target.wrap(self.expression_as(node, target.inner)?))
    }

    pub(super) fn project_optional(
        &mut self,
        node: Ast,
        value: String,
        input: Maybe,
        output: Maybe,
    ) -> Result<String> {
        if input.null && !output.null || input.undefined && !output.undefined {
            return Err(self.error(node, "cannot discard an absence tag"));
        }
        let field = self.project(node, "v".into(), input.inner, output.inner)?;
        let mapped = if field == "v" {
            value
        } else if input.mixed() {
            format!("({value}).map(|item| item.map(|v| {field}))")
        } else {
            format!("({value}).map(|v| {field})")
        };
        Ok(if !input.mixed() && output.mixed() {
            if input.null {
                format!("Some({mapped})")
            } else {
                format!("({mapped}).map(Some)")
            }
        } else {
            mapped
        })
    }

    pub(super) fn narrowed(
        &mut self,
        node: Ast,
        declared: P<Type>,
        value: String,
    ) -> Result<String> {
        let Some(shape) = self.maybe(declared) else {
            return Ok(value);
        };
        let actual = self.checker.get_type_at_location(node);
        if let Some(target) = self.maybe(actual) {
            if shape.mixed() && !target.mixed() {
                // Under !== undefined keep None for null; under !== null
                // keep None for undefined.
                return Ok(if target.null {
                    Self::require_present(value)
                } else {
                    shape.flatten(value)
                });
            }
            return Ok(value);
        }
        if matches!(self.kind(actual), ValueKind::Void | ValueKind::Null) {
            return Ok(format!("{{ let _ = {value}; }}"));
        }
        Ok(Self::require_present(shape.flatten(value)))
    }

    pub(super) fn absence_test(&mut self, node: Ast, null: bool, equals: bool) -> Result<String> {
        let check = if let Some((shape, value)) = self.optional_operand(node)? {
            if (null && !shape.null) || (!null && !shape.undefined) {
                format!("{{ let _ = {value}; false }}")
            } else if null && shape.mixed() {
                format!("matches!({value}, Some(None))")
            } else {
                format!("({value}).is_none()")
            }
        } else {
            let value = self.expression(node)?;
            let kind = self.kind_at(node);
            let absent = if null {
                kind == ValueKind::Null
            } else {
                kind == ValueKind::Void
            };
            format!("{{ let _ = {value}; {absent} }}")
        };
        Ok(if equals { check } else { format!("!({check})") })
    }

    pub(super) fn require_present(value: String) -> String {
        format!("({value}).ok_or_else(|| String::from(\"missing optional value\"))?")
    }

    pub(super) fn optional_property(&mut self, node: Ast, base: Ast, name: &str) -> Result<String> {
        let ty = self.checker.get_type_at_location(base);
        let inner = self.optional_inner(ty).unwrap_or(ty);
        if !field_name(name) {
            return Err(self.error(node, "optional access requires a named data field"));
        }
        let (read, field) = match self.kind(inner) {
            ValueKind::Record => {
                let field = self.field_type(inner, name, node)?;
                (format!("item.f_{name}"), Some(field))
            }
            ValueKind::Array if name == "length" => ("item.length()".into(), None),
            _ => {
                return Err(self.error(
                    node,
                    "optional access requires a data record or array length",
                ))
            }
        };
        let value = self.expression(base)?;
        let Some(shape) = self.maybe(ty) else {
            let read = format!("{{ let item = {value}; {read} }}");
            return match field {
                Some(field) => self.narrowed(node, field, read),
                None => Ok(read),
            };
        };
        let base = shape.flatten(value);
        // ?. introduces undefined, never null. Preserve an explicitly null field.
        let nested = field
            .and_then(|f| self.maybe(f))
            .is_some_and(|f| f.undefined);
        let method = if nested { "and_then" } else { "map" };
        let result = format!("({base}).{method}(|item| {read})");
        let ty = field.unwrap_or_else(|| self.checker.get_number_type());
        let union = self
            .checker
            .get_nullable_type_exported(ty, TypeFlags::Undefined);
        self.narrowed(node, union, result)
    }

    pub(super) fn coalesce(&mut self, node: Ast, left: Ast, right: Ast) -> Result<String> {
        let ty = self.checker.get_type_at_location(left);
        let result = self.checker.get_type_at_location(node);
        let Some((shape, lhs)) = self.optional_operand(left)? else {
            if ty
                .flags()
                .intersects(TypeFlags::Undefined | TypeFlags::Null)
            {
                let value = self.expression(left)?;
                let fallback = self.expression_as(right, result)?;
                return Ok(format!("{{ let _ = {value}; {fallback} }}"));
            }
            if self.kind(ty).scalar()
                || matches!(self.kind(ty), ValueKind::Array | ValueKind::Record)
            {
                return self.expression_as(left, result);
            }
            return Err(self.error(left, "?? requires a supported value or nullish union"));
        };
        let lhs = shape.flatten(lhs);
        let present = self.project(node, "v".into(), shape.inner, result)?;
        let fallback = self.expression_as(right, result)?;
        Ok(format!(
            "(match {lhs} {{ Some(v) => {present}, None => {fallback} }})"
        ))
    }
}
