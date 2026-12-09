use super::{property, unparenthesized, Ast, Lower, ValueKind};
use crate::Result;
use tsrs_ast::{Kind, SymbolFlags};
use tsrs_checker::Type;

impl Lower<'_> {
    pub(super) fn arguments(&mut self, args: &[Ast]) -> Result<Vec<String>> {
        args.iter().map(|&arg| self.expression(arg)).collect()
    }

    pub(super) fn call(&mut self, node: Ast, awaited: bool, json_cast: bool) -> Result<String> {
        if node.kind() != Kind::CallExpression
            || node.as_call_expression().question_dot_token().is_some()
        {
            return Err(self.error(node, "expected a supported call"));
        }
        let call = node.as_call_expression();
        let callee = call.expression();
        let args = call.arguments().nodes();
        if callee.kind() == Kind::PropertyAccessExpression {
            return self.member_call(node, callee, args, awaited, json_cast);
        }
        if callee.kind() != Kind::Identifier {
            return Err(self.error(callee, "requires a named call target"));
        }
        let symbol = self.symbol(callee)?;
        let external = self.imports.get(&symbol).copied();
        if let Some("request" | "requestVoid") = external {
            if !awaited
                || args.len() != 2
                || !args.iter().all(|&arg| self.kind_at(arg) == ValueKind::Text)
            {
                return Err(self.error(
                    node,
                    "requires an awaited host request with operation and JSON text",
                ));
            }
            let values = self.arguments(args)?.join(", ");
            let value = format!("sdk.request_json({values}).await?");
            return match external {
                Some("requestVoid") if !json_cast => Ok(format!("{{ let _ = {value}; }}")),
                Some("request") if json_cast => Ok(value),
                _ => Err(self.error(node, "host values require an explicit decoded result type")),
            };
        }
        let asynchronous = matches!(
            external,
            Some(
                "sleep" | "exists" | "readText" | "writeText" | "mount" | "render" | "pollActions"
            )
        );
        if awaited != asynchronous || json_cast {
            return Err(self.error(node, "await requires a supported OS operation"));
        }
        if self.rust_imports.contains_key(&symbol) {
            return self.rust_call(node, symbol, args);
        }
        if let Some(name @ ("f32" | "u32" | "f32Buffer")) = external {
            return self.numeric_constructor(node, name, args);
        }
        if let Some("label" | "button") = external {
            let (key, text, bounds, click) = match args {
                [key, text, bounds] if external == Some("label") => (key, text, bounds, None),
                [key, text, bounds, action] if external == Some("button") => {
                    (key, text, bounds, Some(action))
                }
                _ => return Err(self.error(node, "invalid view node arguments")),
            };
            let key = self.expression(*key)?;
            let text = self.expression(*text)?;
            self.check_view_bounds(*bounds)?;
            let bounds = self.expression(*bounds)?;
            let click = match click {
                Some(action) => format!("Some({})", self.expression(*action)?),
                None => "None".into(),
            };
            return Ok(format!(
                "{{ let key = {key}; let text = {text}; let bounds = {bounds}; \
                 sdk::view::Node::new(key, text, [bounds.f_x, bounds.f_y, bounds.f_width, bounds.f_height], {click})? }}"
            ));
        }
        let array_operation = match (external, args.len()) {
            (Some("at"), 2) => Some("at"),
            (Some("setAt"), 3) => Some("set_at"),
            _ => None,
        };
        if let (Some(operation), [array, rest @ ..]) = (array_operation, args) {
            // A const binding can be borrowed across evaluation of the index.
            // For a reassignable binding, keep the original array alive.
            if let Some(local) = self.immutable_local(*array) {
                let args = self.arguments(rest)?.join(", ");
                return Ok(format!("sdk::{operation}(&{local}, {args})?"));
            }
            let array = self.expression(*array)?;
            let args = self.arguments(rest)?.join(", ");
            return Ok(format!(
                "{{ let array = {array}; sdk::{operation}(&array, {args})? }}"
            ));
        }
        let mut values = self.arguments(args)?;
        let arity = values.len();
        let target = match external {
            Some("rgb") if arity == 1 => ("sdk::rgb", ""),
            Some("open") if arity == 0 => ("sdk.open", "?"),
            Some("nowMs") if arity == 0 => ("sdk.now_ms", ""),
            Some("print") if arity == 1 => ("sdk.print", ""),
            Some("parseJsonNumber") if arity == 2 => ("sdk::parse_json_number", ""),
            Some("emit") if arity == 1 => ("sdk.emit", "?"),
            Some("sleep") if arity == 1 => ("sdk.sleep", ".await?"),
            Some("exists") if arity == 1 => ("sdk.storage_exists", ".await?"),
            Some("readText") if arity == 1 => ("sdk.storage_read_text", ".await?"),
            Some("writeText") if arity == 2 => ("sdk.storage_write_text", ".await?"),
            Some("mount" | "pollActions") if arity == 1 => {
                values.insert(0, "sdk".into());
                if external == Some("mount") {
                    ("sdk::view::mount", ".await?")
                } else {
                    ("sdk::view::poll_actions", ".await?")
                }
            }
            Some("render") if arity == 2 => {
                values.insert(0, "sdk".into());
                ("sdk::view::render", ".await?")
            }
            Some("boolArg") if arity == 2 => ("sdk.bool_arg", ""),
            Some("colorArg") if arity == 2 => ("sdk.color_arg", ""),
            Some("numberArg") if (2..=4).contains(&arity) => {
                if values.len() == 2 {
                    values.push("f64::NEG_INFINITY".into());
                }
                if values.len() == 3 {
                    values.push("f64::INFINITY".into());
                }
                ("sdk.number_arg", "")
            }
            None if self.functions.contains(&symbol) => (&*self.bindings[&symbol].name, "?"),
            _ => return Err(self.error(node, format!("unsupported call to {}", callee.text()))),
        };
        Ok(format!("{}({}){}", target.0, values.join(", "), target.1))
    }

    fn check_view_bounds(&mut self, bounds: Ast) -> Result<()> {
        let ty = self.checker.get_type_at_location(bounds);
        let properties = self.checker.get_properties_of_type_exported(ty);
        for name in ["x", "y", "width", "height"] {
            let field_type = properties
                .iter()
                .copied()
                .find(|field| {
                    field.name() == name && !field.flags().intersects(SymbolFlags::Optional)
                })
                .and_then(|field| {
                    self.checker
                        .get_type_of_symbol_at_location(field, Some(bounds))
                });
            if field_type.is_none_or(|ty| self.kind(ty) != ValueKind::Number) {
                return Err(self.error(
                    bounds,
                    format!("view bounds require a number field {name:?}"),
                ));
            }
        }
        Ok(())
    }

    fn member_call(
        &mut self,
        node: Ast,
        callee: Ast,
        args: &[Ast],
        awaited: bool,
        json_cast: bool,
    ) -> Result<String> {
        let member = callee.as_property_access_expression();
        if member.question_dot_token().is_some() {
            return Err(self.error(callee, "optional calls are unsupported"));
        }
        let base = member.expression();
        let name = member.name().text();
        if self.global(base, "JSON") {
            return match (name, args) {
                ("stringify", [arg]) if !awaited && !json_cast => {
                    Ok(format!("sdk::json_stringify({})", self.json_value(*arg)?))
                }
                ("parse", [arg]) if !awaited && json_cast => {
                    Ok(format!("sdk::json_parse({})?", self.expression(*arg)?))
                }
                _ => Err(self.error(
                    node,
                    "JSON supports stringify and parse with an explicit decoded result type",
                )),
            };
        }
        if json_cast {
            return Err(self.error(
                node,
                "decoded JSON must come from a host request or JSON.parse",
            ));
        }
        let receiver = self.kind_at(base);
        if awaited != (receiver == ValueKind::Screen && name == "present") {
            return Err(self.error(
                node,
                "screen.present() must be awaited; other calls must be synchronous",
            ));
        }
        if self.global(base, "Math") {
            let arity = match name {
                "floor" | "abs" | "fround" | "sqrt" | "sin" | "cos" => 1,
                "min" | "max" => 2,
                _ => 0,
            };
            if arity == 0 || args.len() != arity {
                return Err(self.error(node, "unsupported Math operation"));
            }
            if name == "floor" {
                let value = unparenthesized(args[0]);
                if value.kind() == Kind::BinaryExpression {
                    let division = value.as_binary_expression();
                    let divisor = unparenthesized(division.right());
                    if division.operator_token().kind() == Kind::SlashToken
                        && divisor.kind() == Kind::NumericLiteral
                        && self.kind_at(division.left()) == ValueKind::Number
                    {
                        if let Ok(divisor) = divisor.text().parse::<std::num::NonZeroU32>() {
                            let dividend = self.expression(division.left())?;
                            return Ok(format!("sdk::floor_div({dividend}, {divisor})"));
                        }
                    }
                }
            }
            let arguments = self.arguments(args)?.join(", ");
            return Ok(match name {
                "fround" => format!("(({arguments}) as f32 as f64)"),
                "sqrt" | "sin" | "cos" => format!("libm::{name}({arguments})"),
                _ => format!("sdk::{name}({arguments})"),
            });
        }
        if receiver == ValueKind::F32Buffer {
            return self.buffer_call(node, base, name, args);
        }
        if base.kind() == Kind::Identifier {
            if let Ok(symbol) = self.symbol(base) {
                if let Some(namespace @ ("f32" | "u32")) = self.imports.get(&symbol).copied() {
                    return self.numeric_method(node, namespace, name, args);
                }
            }
        }
        if self.global(base, "Array") && name == "from" {
            return self.array_from(node, args);
        }
        let target = self.expression(base)?;
        if receiver == ValueKind::Screen {
            return self.screen_call(node, &target, name, args);
        }
        let (method, arity, suffix) = match (receiver, name) {
            (ValueKind::Array, "push") => ("push", 1, ""),
            (ValueKind::Array, "slice") => ("slice", 2, ""),
            (ValueKind::Array, "map") => ("map", 1, "?"),
            (ValueKind::Array, "findIndex") => ("find_index", 1, "?"),
            (ValueKind::Array, "sort") => ("sort", 1, "?"),
            (ValueKind::Set, "has") => ("has", 1, ""),
            (ValueKind::Set, "add") => ("add", 1, ""),
            (ValueKind::Random, "int") => ("int", 2, ""),
            _ => return Err(self.error(node, format!("unsupported method {name}"))),
        };
        if args.len() != arity {
            return Err(self.error(node, format!("{name} requires {arity} argument(s)")));
        }
        let values = if matches!(name, "map" | "findIndex" | "sort") {
            self.array_callback(name, args[0])?
        } else {
            self.arguments(args)?.join(", ")
        };
        Ok(format!("({target}).{method}({values}){suffix}"))
    }

    fn screen_call(&mut self, node: Ast, target: &str, name: &str, args: &[Ast]) -> Result<String> {
        let (method, arity, suffix) = match name {
            // The surface ABI supplies a clear color. Alpha zero leaves the one
            // framebuffer's pixels and its damage list unchanged.
            "begin" if args.is_empty() => return Ok(format!("({target}).begin(0.0_f64)?")),
            "begin" => ("begin", 1, "?"),
            "info" => ("info", 0, "?"),
            "close" => ("close", 0, ""),
            "present" => ("present", 0, ".await?"),
            "fillRect" => ("fill_rect", 5, "?"),
            "rect" => ("rect", 5, "?"),
            "line" => ("line", 5, "?"),
            "fillCircle" => ("fill_circle", 4, "?"),
            "circle" => ("circle", 4, "?"),
            "fillRoundRect" => ("fill_round_rect", 6, "?"),
            "roundRect" => ("round_rect", 6, "?"),
            "fillTriangle" => ("fill_triangle", 7, "?"),
            "text" => ("text", args.len().clamp(3, 4), "?"),
            _ => return Err(self.error(node, format!("unsupported screen method {name}"))),
        };
        if args.len() != arity {
            return Err(self.error(node, format!("unsupported arguments to screen.{name}")));
        }
        let values = if name == "text" {
            let mut values = self.arguments(&args[..3])?;
            values.push(self.text_options(args.get(3).copied())?);
            values
        } else if name == "fillTriangle" {
            let points = self.arguments(&args[..6])?.join(", ");
            vec![format!("[{points}]"), self.expression(args[6])?]
        } else {
            self.arguments(args)?
        };
        Ok(format!(
            "({target}).{method}({}){suffix}",
            values.join(", ")
        ))
    }

    fn text_options(&mut self, options: Option<Ast>) -> Result<String> {
        let mut fields = Vec::new();
        if let Some(node) = options {
            if node.kind() != Kind::ObjectLiteralExpression {
                return Err(self.error(node, "text options must be a literal"));
            }
            for &item in node.properties() {
                let field = match (item.kind(), property(item)) {
                    (Kind::PropertyAssignment, Some("fontSize")) => "size",
                    (Kind::PropertyAssignment, Some("color")) => "color",
                    _ => {
                        return Err(
                            self.error(item, "text supports fontSize and color literal fields")
                        );
                    }
                };
                let value = self.expression(item.as_property_assignment().initializer())?;
                fields.push(format!("{field}: {value}"));
            }
        }
        Ok(format!(
            "sdk::TextOptions {{ {}..sdk::TextOptions::default() }}",
            fields
                .into_iter()
                .map(|field| format!("{field}, "))
                .collect::<String>()
        ))
    }

    fn array_from(&mut self, node: Ast, args: &[Ast]) -> Result<String> {
        let [options, callback] = args else {
            return Err(self.error(node, "requires Array.from({ length }, (_, index) => value)"));
        };
        if options.kind() != Kind::ObjectLiteralExpression
            || callback.kind() != Kind::ArrowFunction
            || callback.parameters().len() != 2
        {
            return Err(self.error(node, "requires Array.from({ length }, (_, index) => value)"));
        }
        let [length] = options.properties() else {
            return Err(self.error(*options, "Array.from requires only a length field"));
        };
        if length.kind() != Kind::PropertyAssignment || property(*length) != Some("length") {
            return Err(self.error(*length, "Array.from requires a length field"));
        }
        let length = self.expression(length.as_property_assignment().initializer())?;
        let callback = self.closure(*callback, true)?;
        Ok(format!("sdk::Array::from_length({length}, {callback})?"))
    }

    fn array_callback(&mut self, method: &str, callback: Ast) -> Result<String> {
        if method == "map" && callback.kind() == Kind::Identifier {
            let symbol = self.symbol(callback)?;
            if self.functions.contains(&symbol) {
                return Ok(format!("|value| {}(value)", self.bindings[&symbol].name));
            }
        }
        let arity = match method {
            "findIndex" => 1..=2,
            "map" => 1..=1,
            _ => 2..=2,
        };
        if callback.kind() != Kind::ArrowFunction || !arity.contains(&callback.parameters().len()) {
            return Err(self.error(callback, format!("unsupported {method} callback")));
        }
        let function = self.closure(callback, false)?;
        if method == "findIndex" && callback.parameters().len() == 1 {
            Ok(format!("|value, _| ({function})(value)"))
        } else {
            Ok(function)
        }
    }

    pub(super) fn construct(&mut self, node: Ast) -> Result<String> {
        let callee = node.as_new_expression().expression();
        let values = node.arguments();
        if callee.kind() != Kind::Identifier {
            return Err(self.error(node, "requires a named constructor"));
        }
        let symbol = self.symbol(callee)?;
        if self.imports.get(&symbol) == Some(&"Random") && values.len() == 1 {
            return Ok(format!("sdk::Random::new({})", self.expression(values[0])?));
        }
        if self.global(callee, "Set") && values.len() <= 1 {
            let ty = self.checker.get_type_at_location(node);
            self.rust_type(ty, node)?;
            return match values {
                [] => Ok("sdk::Set::new()".into()),
                [arg] if self.kind_at(*arg) == ValueKind::Array => {
                    Ok(format!("sdk::Set::from_array({})", self.expression(*arg)?))
                }
                _ => Err(self.error(node, "Set requires an array of strings")),
            };
        }
        Err(self.error(node, "unsupported constructor"))
    }

    pub(super) fn cast_json(&mut self, node: Ast) -> Result<String> {
        let input = unparenthesized(node.as_as_expression().expression());
        let awaited = input.kind() == Kind::AwaitExpression;
        let call = if awaited {
            unparenthesized(input.as_await_expression().expression())
        } else {
            input
        };
        let json = self.call(call, awaited, true)?;
        let ty = self.checker.get_type_at_location(node);
        let decoded = self.decode_json(ty, "&json", node)?;
        Ok(format!("{{ let json = {json}; {decoded} }}"))
    }

    fn json_value(&mut self, node: Ast) -> Result<String> {
        let node = unparenthesized(node);
        Ok(match node.kind() {
            Kind::NullKeyword => "serde_json::Value::Null".into(),
            Kind::ArrayLiteralExpression => {
                let values = node
                    .elements()
                    .iter()
                    .map(|&value| self.json_value(value))
                    .collect::<Result<Vec<_>>>()?;
                format!(
                    "serde_json::Value::Array(alloc::vec![{}])",
                    values.join(", ")
                )
            }
            Kind::ObjectLiteralExpression => {
                let mut out = String::from("{ let mut object = serde_json::Map::new(); ");
                for &item in node.properties() {
                    let Some(key) =
                        property(item).filter(|_| item.kind() == Kind::PropertyAssignment)
                    else {
                        return Err(self.error(item, "JSON requires explicit named fields"));
                    };
                    let value = self.json_value(item.as_property_assignment().initializer())?;
                    out.push_str(&format!("object.insert(String::from({key:?}), {value}); "));
                }
                out.push_str("serde_json::Value::Object(object) }");
                out
            }
            _ => match self.kind_at(node) {
                ValueKind::Number => format!("sdk::json_number({})", self.expression(node)?),
                ValueKind::Bool | ValueKind::Text => {
                    format!("serde_json::Value::from({})", self.expression(node)?)
                }
                _ => return Err(self.error(node, "JSON supports scalar values and plain literals")),
            },
        })
    }

    fn decode_json(&mut self, ty: tsrs_core::P<Type>, json: &str, node: Ast) -> Result<String> {
        Ok(match self.kind(ty) {
            ValueKind::Number => format!("sdk::decode_number({json})?"),
            ValueKind::Bool => format!("sdk::decode_boolean({json})?"),
            ValueKind::Text => format!("sdk::decode_string({json})?"),
            ValueKind::Array => {
                let value = self.array_item(ty, node)?;
                let inner = self.decode_json(value, "item", node)?;
                format!("sdk::decode_array({json}, |item| Ok({inner}))?")
            }
            ValueKind::Record => {
                let record = self.record(ty, node)?;
                let mut fields = Vec::new();
                for &symbol in self.checker.get_properties_of_type_exported(ty) {
                    let name = symbol.name();
                    if symbol.flags().contains(SymbolFlags::Optional) {
                        return Err(self.error(node, "JSON fields must be required"));
                    }
                    let ty = self
                        .checker
                        .get_type_of_symbol_at_location(symbol, Some(node))
                        .ok_or_else(|| {
                            self.error(node, format!("cannot resolve JSON field {name}"))
                        })?;
                    let value = self.decode_json(ty, &format!("&({json})[{name:?}]"), node)?;
                    fields.push(format!("f_{name}: {value}"));
                }
                format!("Record{record} {{ {} }}", fields.join(", "))
            }
            _ => return Err(self.error(node, "unsupported JSON result type")),
        })
    }
}
