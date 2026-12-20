//! Fixed-size, statically bound service calls. No JSON fallback on failure:
//! retrying a side-effecting operation through another channel is unsafe.
use super::{field_name, Ast, Kind, Lower, SymbolFlags, Type, ValueKind, P};
use crate::{
    contract::{Output, Scalar, Signature},
    extensions::Operation,
    Result,
};
use std::collections::BTreeMap;

impl Lower<'_> {
    fn native_scalar(&self, ty: P<Type>) -> Option<Scalar> {
        if ty == self.checker.get_number_type() {
            Some(Scalar::Number)
        } else if ty == self.checker.get_boolean_type() {
            Some(Scalar::Boolean)
        } else {
            None
        }
    }

    pub(super) fn native_service(
        &mut self,
        node: Ast,
        args: &[Ast],
        op: &Operation,
        declaration: Ast,
        capture: Option<Ast>,
    ) -> Result<String> {
        let mut sig = Signature {
            version: op.version,
            optional: op.optional,
            args: Vec::new(),
            output: Output::Void,
        };
        let unsupported = |this: &Self, what: &str| {
            this.error(node, format!(
                "native service {} v{}: {what}; expected number, boolean, void result or flat numeric/boolean result fields; use Rust JSON delivery for other types",
                op.service, op.version
            ))
        };
        for &param in declaration.parameters() {
            let name = param
                .name()
                .filter(|n| n.kind() == Kind::Identifier)
                .ok_or_else(|| unsupported(self, "unnamed parameter"))?;
            let ty = self.checker.get_type_at_location(name);
            let scalar = self.native_scalar(ty).ok_or_else(|| {
                unsupported(self, &format!("unsupported parameter {}", name.text()))
            })?;
            sig.args.push((name.text().to_owned(), scalar));
        }
        let service = &op.service;
        let checked = |value: &str, ty: Scalar| match ty {
            Scalar::Number => {
                format!("crate::services::finite(\"{service} invalid number\", {value})?")
            }
            Scalar::Boolean => value.to_owned(),
        };
        let promise = self.checker.get_type_at_location(node);
        let result = self.awaited(promise, node)?;
        let project = if let Some(scalar) = self.native_scalar(result) {
            sig.output = Output::Scalar(scalar);
            checked("reply", scalar)
        } else if result == self.checker.get_void_type() {
            "reply".to_owned()
        } else if self.kind(result) == ValueKind::Record
            && self
                .checker
                .get_index_infos_of_type_exported(result)
                .is_empty()
            && !self
                .checker
                .type_has_call_or_construct_signatures_exported(result)
        {
            let mut fields = BTreeMap::new();
            for &symbol in self.checker.get_properties_of_type_exported(result) {
                let key = symbol.name();
                let ty = self.checker.get_type_of_symbol_exported(symbol);
                let scalar = self
                    .native_scalar(ty)
                    .filter(|_| {
                        field_name(key) && !symbol.flags().intersects(SymbolFlags::Optional)
                    })
                    .ok_or_else(|| unsupported(self, &format!("unsupported result field {key}")))?;
                fields.insert(key.to_owned(), scalar);
            }
            let record = self.record(result, node)?;
            let values = fields
                .iter()
                .map(|(k, ty)| format!("f_{k}: {}", checked(&format!("reply.f_{k}"), *ty)))
                .collect::<Vec<_>>()
                .join(",");
            sig.output = Output::Record(fields);
            format!("Record{record} {{ {values} }}")
        } else {
            return Err(unsupported(self, "unsupported result"));
        };
        let id = sig.ident(&op.service);
        // TS evaluates all arguments, in order, before entering a host call.
        // Do not suppress a later argument's side effect when checking a number.
        let mut setup = String::new();
        let mut values = String::new();
        if sig.args.len() != args.len() {
            return Err(unsupported(self, "wrong argument count"));
        }
        for (i, (arg, (_, ty))) in self.arguments(args)?.into_iter().zip(&sig.args).enumerate() {
            let var = format!("arg{i}");
            setup.push_str(&format!("let {var} = {arg}; "));
            values.push_str(&format!(", {}", checked(&var, *ty)));
        }
        let mut request = String::new();
        if sig.optional {
            request.push_str(&format!(
                "crate::services::require(sdk.host,{service:?},{})?; ",
                sig.version
            ));
        }
        request.push_str(&format!(
            "crate::services::Host::call_{id}(sdk.host{values}).await"
        ));
        self.services
            .native
            .insert(&op.service, sig)
            .map_err(|e| self.error(node, e))?;
        if let Some(wrapper) = capture {
            let request = format!("async {{ {request} }}.await.map_err(sdk::ServiceFailure::host)");
            let output = self.service_outcome(wrapper, service, &request, &project)?;
            return Ok(format!("{{ {setup}{output} }}"));
        }
        Ok(format!(
            "{{ {setup}let reply = {{ {request} }}?; {project} }}"
        ))
    }
}
