use super::{device, property, unparenthesized, Ast, ClosureKind, Lower, ValueKind};
use crate::Result;
use tsrs_ast::{Kind, SymbolFlags};
use tsrs_checker::Type;
use tsrs_core::P;

// Keep admission and reactive analysis on the same built-in signatures.
pub(super) fn math_arity(name: &str) -> usize {
    match name {
        "floor" | "abs" | "fround" | "sqrt" | "sin" | "cos" => 1,
        "min" | "max" | "atan2" => 2,
        _ => 0,
    }
}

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
        if !awaited && !json_cast && self.global(callee, "String") && args.len() == 1 {
            if let Some(message) = self.caught_message(args[0]) {
                return Ok(format!("(if {message}.is_empty() {{ String::from(\"Error\") }} else {{ sdk::join(String::from(\"Error: \"), {message}.clone()) }})"));
            }
        }
        let symbol = self.symbol(callee)?;
        if let Some(super::reactive::Reactive::Computed(deps)) = self.reactive.get(&symbol) {
            if awaited || json_cast || node.type_argument_list().is_some() || !args.is_empty() {
                return Err(self.error(
                    node,
                    "call a computed value synchronously without arguments",
                ));
            }
            if deps.is_none() {
                return Err(self.error(node,
                    "calling a computed value requires a pure, traceable expression; move effects and sampling out of computed"));
            }
            return Ok(format!("{}()?", self.bindings[&symbol].name));
        }
        if matches!(
            self.reactive.get(&symbol),
            Some(super::reactive::Reactive::Tracker(_))
        ) {
            if awaited
                || json_cast
                || node.type_argument_list().is_some()
                || !(1..=8).contains(&args.len())
            {
                return Err(self.error(
                    node,
                    "call a change tracker synchronously with 1..8 scalar inputs",
                ));
            }
            let signature: Vec<_> = args.iter().map(|&arg| self.kind_at(arg)).collect();
            let Some(super::reactive::Reactive::Tracker(shape)) = self.reactive.get_mut(&symbol)
            else {
                unreachable!()
            };
            if shape.get_or_insert_with(|| signature.clone()) != &signature {
                return Err(self.error(node, "use one fixed argument signature per change tracker"));
            }
            let mut keys = Vec::new();
            for (&arg, kind) in args.iter().zip(signature) {
                let value = self.expression(arg)?;
                keys.push(match kind {
                    ValueKind::Number => format!("sdk::reactive::number_key({value})"),
                    ValueKind::Bool => value,
                    _ => return Err(self.error(arg, "track only numbers and booleans")),
                });
            }
            let name = &self.bindings[&symbol].name;
            return Ok(format!(
                "{{ let key=({},); {name}.replace(Some(key)) != Some(key) }}",
                keys.join(",")
            ));
        }
        let external = self.imports.get(&symbol).copied();
        if external == Some("serviceResult") {
            let bad_call = |this: &Self| {
                this.error(
                    node,
                    "use await serviceResult(importedExtension(...)) with inferred types",
                )
            };
            if !awaited || json_cast || args.len() != 1 || node.type_argument_list().is_some() {
                return Err(bad_call(self));
            }
            let inner = unparenthesized(args[0]);
            if inner.kind() != Kind::CallExpression
                || inner.as_call_expression().question_dot_token().is_some()
            {
                return Err(bad_call(self));
            }
            let target = inner.as_call_expression().expression();
            if target.kind() != Kind::Identifier {
                return Err(bad_call(self));
            }
            let symbol = self.symbol(target)?;
            let Some((op, declaration)) = self.extension_imports.get(&symbol).cloned() else {
                return Err(bad_call(self));
            };
            return self.extension_call(inner, op, declaration, Some(node));
        }
        if let Some((op, declaration)) = self.extension_imports.get(&symbol).cloned() {
            if !awaited || json_cast {
                return Err(self.error(node, "extension calls require await"));
            }
            return self.extension_call(node, op, declaration, None);
        }
        // Register calls, not imports or mere construction of TSX values.
        match external {
            Some("nowMs") => {
                self.services.core.insert("clock");
            }
            Some("sleep" | "runView") => self.services.core.extend(["clock", "sleep"]),
            Some("print" | "emit") => {
                self.services.core.insert("log");
            }
            Some("request" | "requestVoid") => {
                self.services.core.insert("json");
            }
            Some("supports") => {
                self.services.core.insert("supports");
            }
            Some("boolArg" | "numberArg" | "colorArg") => {
                self.services.core.insert("args");
            }
            _ => {}
        }
        let standard = match external {
            Some("open") => Some("display"),
            Some("exists" | "readText" | "writeText") => Some("storage"),
            Some("mount" | "render" | "runView" | "pollActions") => Some("view"),
            Some("unmount" | "runPage") => {
                self.services.standard.insert("view.unmount".into());
                Some("view")
            }
            _ => None,
        };
        if let Some(service) = standard {
            self.services.standard.insert(service.into());
        }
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
            let op = unparenthesized(args[0]);
            if matches!(
                op.kind(),
                Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral
            ) {
                if embedts_device::Service::ALL
                    .iter()
                    .any(|service| service.name() == op.text())
                    || matches!(
                        op.text(),
                        "hardware.button"
                            | "hardware.feedback"
                            | "hardware.snapshot"
                            | "audio.tone"
                    )
                {
                    return Err(self.error(node, "use the typed device operation instead of JSON"));
                }
                if device::requires_version(op.text()) {
                    self.services.standard.insert(op.text().to_owned());
                }
            }
            let values = self.arguments(args)?.join(", ");
            let value = format!("sdk.request_json({values}).await?");
            return match external {
                Some("requestVoid") if !json_cast => Ok(format!("{{ let _ = {value}; }}")),
                Some("request") if json_cast => Ok(value),
                _ => Err(self.error(node, "host values require an explicit decoded result type")),
            };
        }
        let device_op = external.and_then(device::operation);
        let asynchronous = device_op.is_some()
            || matches!(
                external,
                Some(
                    "sleep"
                        | "exists"
                        | "readText"
                        | "writeText"
                        | "mount"
                        | "unmount"
                        | "runPage"
                        | "render"
                        | "runView"
                        | "pollActions"
                        | "supports"
                        | "readTouch"
                        | "readMotion"
                )
            );
        let user_async = self.functions.get(&symbol).is_some_and(|node| {
            node.modifier_flags()
                .intersects(tsrs_ast::ModifierFlags::Async)
        });
        if awaited != (asynchronous || user_async) || json_cast {
            return Err(self.error(node, "await requires a supported OS operation"));
        }
        if self.rust_imports.contains_key(&symbol) {
            return self.rust_call(node, symbol, args);
        }
        if let Some(&declaration) = self.functions.get(&symbol) {
            let values = self.local_arguments(node, declaration, args)?;
            let suffix = if user_async { ".await" } else { "" };
            let value = format!("{}({}){suffix}?", self.bindings[&symbol].name, values);
            let mut returned = self.function_result(declaration);
            let mut target = self.checker.get_type_at_location(node);
            if user_async {
                returned = self.awaited(returned, node)?;
                target = self.awaited(target, node)?;
            }
            return self.project(node, value, returned, target);
        }
        if let Some(name @ ("f32" | "u32" | "f32Buffer" | "numberArray")) = external {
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
            let args = match rest {
                [index, value] => {
                    let ty = self.checker.get_type_at_location(*array);
                    let item = self.array_item(ty, *array)?;
                    format!(
                        "{}, {}",
                        self.expression(*index)?,
                        self.expression_as(*value, item)?
                    )
                }
                _ => self.arguments(rest)?.join(", "),
            };
            // A const binding can be borrowed across evaluation of the index.
            // For a reassignable binding, keep the original array alive.
            if let Some(local) = self.immutable_local(*array) {
                return Ok(format!("sdk::{operation}(&{local}, {args})?"));
            }
            let array = self.expression(*array)?;
            return Ok(format!(
                "{{ let array = {array}; sdk::{operation}(&array, {args})? }}"
            ));
        }
        if let Some((op, count)) = device_op {
            if count != args.len() {
                return Err(self.error(node, "invalid device arguments"));
            }
            self.services.standard.insert(op.to_string());
            match external {
                Some("readBattery") => return self.battery(node),
                Some("feedback") => return Ok("sdk::device::feedback(sdk).await?".into()),
                Some("buttonPressed" | "tone") => {
                    let function = if external == Some("tone") {
                        "tone"
                    } else {
                        "button"
                    };
                    let values = self.arguments(args)?.join(",");
                    return Ok(format!("sdk::device::{function}(sdk,{values}).await?"));
                }
                _ => {}
            }
            return self.service_call(node, args, op, None);
        }
        if external == Some("rgb") && args.len() == 1 {
            return self.color(args[0], true);
        }
        if external == Some("runPage") {
            return self.page(node, args);
        }
        if external == Some("runView") {
            if let [view] = args {
                return self.inline_view(*view);
            }
            if args.len() != 2
                || args.iter().any(|arg| {
                    arg.kind() != Kind::ArrowFunction
                        || arg
                            .modifier_flags()
                            .intersects(tsrs_ast::ModifierFlags::Async)
                })
                || !args[0].parameters().is_empty()
                || args[1].parameters().len() != 1
                || {
                    let result = self.function_result(args[1]);
                    self.kind(result)
                } != ValueKind::Void
            {
                return Err(self.error(
                    node,
                    "runView requires synchronous () => view and (action) => void arrow functions",
                ));
            }
            let view = self.closure(args[0], ClosureKind::Ordinary, None)?;
            let update = self.closure(args[1], ClosureKind::ViewAction, None)?;
            return Ok(format!(
                "sdk::view::run_borrowed(sdk, {view}, {update}).await?"
            ));
        }
        let mut values = self.arguments(args)?;
        let arity = values.len();
        let target = match external {
            Some(name @ ("readMotion" | "readTouch")) if arity == 1 => {
                return self.input(node, name == "readMotion", &values[0]);
            }
            Some("supports") if arity == 2 => {
                values.insert(0, "sdk".into());
                ("sdk::device::supports", ".await?")
            }
            Some("open") if arity == 0 => ("sdk.open", "?"),
            Some("nowMs") if arity == 0 => ("sdk.now_ms", ""),
            Some("print") if arity == 1 => ("sdk.print", ""),
            Some("parseJsonNumber") if arity == 2 => ("sdk::parse_json_number", ""),
            Some("emit") if arity == 1 => ("sdk.emit", "?"),
            Some("sleep") if arity == 1 => ("sdk.sleep", ".await?"),
            Some("exists") if arity == 1 => ("sdk.storage_exists", ".await?"),
            Some("readText") if arity == 1 => ("sdk.storage_read_text", ".await?"),
            Some("writeText") if arity == 2 => ("sdk.storage_write_text", ".await?"),
            Some("unmount") if arity == 1 => {
                values.insert(0, "sdk".into());
                ("sdk::view::unmount", ".await?")
            }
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
        if !awaited && !json_cast {
            if let Some(value) = self.reactive_call(base, name, args)? {
                return Ok(value);
            }
        }
        if self.global(base, "JSON") {
            return match (name, args) {
                ("stringify", [arg]) if !awaited && !json_cast => {
                    let mut out = String::from("{ let mut json = String::new(); ");
                    self.write_json(*arg, &mut out)?;
                    out.push_str("json }");
                    Ok(out)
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
        if awaited != (receiver == ValueKind::Screen && matches!(name, "present" | "frame")) {
            return Err(self.error(
                node,
                if name == "frame" {
                    "screen.frame() must be awaited"
                } else {
                    "screen.present() must be awaited"
                },
            ));
        }
        if self.global(base, "Math") {
            let arity = math_arity(name);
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
                            if let Some(code) = self.integer_floor(division.left(), divisor.get()) {
                                return Ok(code);
                            }
                            let dividend = self.expression(division.left())?;
                            return Ok(format!("sdk::floor_div({dividend}, {divisor})"));
                        }
                    }
                }
            }
            let arguments = self.arguments(args)?.join(", ");
            return Ok(match name {
                "fround" => format!("(({arguments}) as f32 as f64)"),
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
        if receiver == ValueKind::Frame {
            if !self.drawing || matches!(name, "frame" | "begin" | "present" | "close" | "info") {
                return Err(self.error(
                    node,
                    "Frame only supports drawing inside its synchronous scope",
                ));
            }
            let target = self
                .immutable_local(base)
                .ok_or_else(|| self.error(base, "use the Frame parameter directly"))?;
            return self.screen_call(node, &target, name, args);
        }
        if receiver == ValueKind::Screen {
            if self.drawing {
                return Err(self.error(node, "use the borrowed Frame inside drawing code"));
            }
            let target = match self.immutable_local(base) {
                Some(local) => local,
                None => self.expression(base)?,
            };
            return self.screen_call(node, &target, name, args);
        }
        let target = self.expression(base)?;
        let (method, arity, suffix) = match (receiver, name) {
            (ValueKind::Array, "push") => ("push", 1, ""),
            (ValueKind::Array, "slice") => ("slice", 2, ""),
            (ValueKind::Array, "forEach") => ("for_each", 1, "?"),
            (ValueKind::Array, "filter") => ("filter", 1, "?"),
            (ValueKind::Array, "find") => ("find", 1, "?"),
            (ValueKind::Array, "some") => ("find_index", 1, "? >= 0.0"),
            (ValueKind::Array, "every") => ("find_index", 1, "? < 0.0"),
            (ValueKind::Array, "findIndex") => ("find_index", 1, "?"),
            (ValueKind::Array, "sort") => ("sort", 1, "?"),
            (ValueKind::Set | ValueKind::Map, "delete") => ("delete", 1, ""),
            (ValueKind::Set | ValueKind::Map, "clear") => ("clear", 0, ""),
            (ValueKind::Set | ValueKind::Map, "has") => ("has", 1, ""),
            (ValueKind::Map, "set") => ("set", 2, ""),
            (ValueKind::Map, "get") => ("get", 1, ""),
            (ValueKind::Set, "add") => ("add", 1, ""),
            (ValueKind::Random, "int") => ("int", 2, ""),
            _ => return Err(self.error(node, format!("unsupported method {name}"))),
        };
        if args.len() != arity {
            return Err(self.error(node, format!("{name} requires {arity} argument(s)")));
        }
        let values = if matches!(receiver, ValueKind::Set | ValueKind::Map) && arity > 0 {
            let set = self.checker.get_type_at_location(base);
            let item = self.array_item(set, base)?;
            let arg = self.expression_as(args[0], item)?;
            let key = if self.kind(item) == ValueKind::Number {
                format!("sdk::set_number_key({arg})")
            } else {
                arg
            };
            if name == "set" {
                let value = self.map_value(set, base)?;
                format!("{key}, {}", self.expression_as(args[1], value)?)
            } else {
                key
            }
        } else if receiver == ValueKind::Array && name != "slice" {
            let ty = self.checker.get_type_at_location(base);
            let item = self.array_item(ty, base)?;
            if name == "find" && self.kind(item) == ValueKind::Optional {
                return Err(self.error(node, "find requires nonoptional array elements"));
            }
            if name == "push" {
                self.expression_as(args[0], item)?
            } else {
                self.array_callback(name, args[0], item, None)?
            }
        } else {
            self.arguments(args)?.join(", ")
        };
        Ok(format!("(({target}).{method}({values}){suffix})"))
    }

    fn screen_call(&mut self, node: Ast, target: &str, name: &str, args: &[Ast]) -> Result<String> {
        let (method, arity, suffix) = match name {
            // The surface ABI supplies a clear color. Alpha zero leaves the one
            // framebuffer's pixels and its damage list unchanged.
            "frame" => return self.frame_call(node, target, args),
            "begin" if args.is_empty() => return Ok(format!("({target}).begin(0.0_f64)?")),
            "begin" => ("begin", 1, "?"),
            "info" => ("info", 0, "?"),
            "close" => ("close", 0, ""),
            "present" if args.len() == 1 => return self.jsx_scene(target, args[0]),
            "present" => ("present", 0, ".await?"),
            "fillRect" => ("fill_rect", 5, "?"),
            "rect" => ("rect", 5, "?"),
            "line" => ("line", 5, "?"),
            "waveform" => {
                self.services.standard.insert("display.waveform".into());
                ("waveform", 8, "?")
            }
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
        if name == "info" {
            // Convert the host DTO once, at its boundary. From here on Info
            // uses the same structural record as a TS literal or parameter.
            let ty = self.checker.get_type_at_location(node);
            let record = self.record(ty, node)?;
            let mut fields = Vec::new();
            for (name, ty) in &self.records[record].fields {
                if ty != "f64"
                    || !matches!(
                        name.as_str(),
                        "width" | "height" | "bpp" | "framebuffer_count"
                    )
                {
                    return Err(self.error(node, "unsupported screen info field"));
                }
                fields.push(format!("f_{name}: info.f_{name}"));
            }
            return Ok(format!(
                "{{ let info = ({target}).info()?; Record{record} {{ {} }} }}",
                fields.join(", ")
            ));
        }
        let values = if name == "text" {
            let mut values = self.arguments(&args[..3])?;
            values.push(self.text_options(args.get(3).copied())?);
            values
        } else if name == "fillTriangle" {
            let points = self.arguments(&args[..6])?.join(", ");
            vec![format!("[{points}]"), self.color(args[6], false)?]
        } else if let Some((&color, coords)) = args.split_last() {
            let mut values = self.arguments(coords)?;
            values.push(self.color(color, false)?);
            values
        } else {
            Vec::new()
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
                let expr = item.as_property_assignment().initializer();
                let value = if field == "color" {
                    self.color(expr, false)?
                } else {
                    self.expression(expr)?
                };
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

    // These two factories allocate a new array. Apply the contextual item type
    // inside the mapper, without copying a populated or aliased array.
    pub(super) fn array_call(&mut self, node: Ast, target: P<Type>) -> Result<String> {
        let call = node.as_call_expression();
        let callee = call.expression();
        if callee.kind() == Kind::PropertyAccessExpression && call.question_dot_token().is_none() {
            let member = callee.as_property_access_expression();
            if member.question_dot_token().is_some() {
                return Err(self.error(callee, "optional calls are unsupported"));
            }
            let base = member.expression();
            let args = call.arguments().nodes();
            match member.name().text() {
                "from" if self.global(base, "Array") => {
                    let output = self.array_item(target, node)?;
                    return self.array_from(node, args, output);
                }
                "map" if self.kind_at(base) == ValueKind::Array => {
                    let [callback] = args else {
                        return Err(self.error(node, "map requires one callback"));
                    };
                    let ty = self.checker.get_type_at_location(base);
                    let item = self.array_item(ty, base)?;
                    let output = self.array_item(target, node)?;
                    let array = self.expression(base)?;
                    let mapper = self.array_callback("map", *callback, item, Some(output))?;
                    return Ok(format!("({array}).map({mapper})?"));
                }
                _ => {}
            }
        }
        let actual = self.checker.get_type_at_location(node);
        let value = self.call(node, false, false)?;
        self.project(node, value, actual, target)
    }

    fn array_from(&mut self, node: Ast, args: &[Ast], output: P<Type>) -> Result<String> {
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
        if property(*length) != Some("length") {
            return Err(self.error(*length, "Array.from requires a length field"));
        }
        let length = match length.kind() {
            Kind::PropertyAssignment => {
                self.expression(length.as_property_assignment().initializer())?
            }
            Kind::ShorthandPropertyAssignment => {
                let symbol = self
                    .checker
                    .get_shorthand_assignment_value_symbol(Some(*length))
                    .ok_or_else(|| self.error(*length, "cannot resolve length"))?;
                self.local(length.name().unwrap(), symbol)?
            }
            _ => return Err(self.error(*length, "Array.from requires a length field")),
        };
        let callback = self.closure(*callback, ClosureKind::ArrayFrom, Some(output))?;
        Ok(format!("sdk::Array::from_length({length}, {callback})?"))
    }

    fn array_callback(
        &mut self,
        method: &str,
        callback: Ast,
        item: P<Type>,
        output: Option<P<Type>>,
    ) -> Result<String> {
        let callback = unparenthesized(callback);
        let (declaration, function) = match callback.kind() {
            Kind::Identifier => {
                let symbol = self.symbol(callback)?;
                let Some(&declaration) = self.functions.get(&symbol) else {
                    return Err(self.error(callback, format!("unsupported {method} callback")));
                };
                (declaration, self.bindings[&symbol].name.clone())
            }
            Kind::ArrowFunction => (
                callback,
                self.closure(callback, ClosureKind::Ordinary, output)?,
            ),
            _ => return Err(self.error(callback, format!("unsupported {method} callback"))),
        };
        if declaration
            .modifier_flags()
            .intersects(tsrs_ast::ModifierFlags::Async)
        {
            return Err(self.error(callback, "array callbacks must be synchronous"));
        }
        let params = declaration.parameters();
        if params.iter().any(|p| {
            p.initializer().is_some()
                || p.as_parameter_declaration().question_token().is_some()
                || p.as_parameter_declaration().dot_dot_dot_token().is_some()
        }) {
            return Err(self.error(
                callback,
                "callback parameters cannot be optional, defaulted or rest",
            ));
        }
        if params.len() > 2 {
            return Err(self.error(
                callback,
                format!("{method} callbacks support at most two parameters"),
            ));
        }
        let mut args = Vec::new();
        for (index, &param) in params.iter().enumerate() {
            let name = if index == 0 { "first" } else { "second" };
            let ty = self.checker.get_type_at_location(param.name().unwrap());
            if index == 1 && method != "sort" {
                if self.kind(ty) != ValueKind::Number {
                    return Err(self.error(callback, "array callback index must be a number"));
                }
                args.push(name.to_owned());
            } else {
                args.push(self.project(callback, name.to_owned(), item, ty)?);
            }
        }
        let invoke = format!("({function})({})?", args.join(", "));
        let result = match (method, output) {
            ("findIndex" | "find" | "filter" | "some" | "every", _) => {
                let returned = self.function_result(declaration);
                let test = self.truth(&invoke, self.kind(returned), callback)?;
                // every stops at the first failure, some at the first match.
                if method == "every" {
                    format!("!({test})")
                } else {
                    test
                }
            }
            ("forEach", _) => format!("{{ let _ = {invoke}; }}"),
            ("map", Some(output)) if callback.kind() == Kind::Identifier => {
                let returned = self.function_result(declaration);
                self.project(callback, invoke, returned, output)?
            }
            _ => invoke,
        };
        Ok(format!("|first, second| Ok({result})"))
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
        if self.global(callee, "Map") {
            if !values.is_empty() {
                return Err(self.error(
                    node,
                    "Map requires an empty constructor; add entries with set",
                ));
            }
            let ty = self.checker.get_type_at_location(node);
            return Ok(format!("<{}>::new()", self.rust_type(ty, node)?));
        }
        if self.global(callee, "Set") && values.len() <= 1 {
            let ty = self.checker.get_type_at_location(node);
            let native = self.rust_type(ty, node)?;
            let Some(&arg) = values.first() else {
                return Ok(format!("<{native}>::new()"));
            };
            let literal = unparenthesized(arg);
            if literal.kind() == Kind::ArrayLiteralExpression && literal.elements().is_empty() {
                return Ok(format!("<{native}>::new()"));
            }
            if self.kind_at(arg) != ValueKind::Array {
                return Err(self.error(node, "Set requires an array of scalar values"));
            }
            let item = self.array_item(ty, node)?;
            let method = if self.kind(item) == ValueKind::Number {
                "from_numbers"
            } else {
                "from_array"
            };
            return Ok(format!("<{native}>::{method}({})", self.expression(arg)?));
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
        // Validate the complete layout (including recursion) before decoding.
        self.rust_type(ty, node)?;
        let decoded = self.decode_json(ty, "&json", node, !awaited)?;
        Ok(format!("{{ let json = {json}; {decoded} }}"))
    }

    fn extension_call(
        &mut self,
        node: Ast,
        op: crate::extensions::Operation,
        declaration: Ast,
        capture: Option<Ast>,
    ) -> Result<String> {
        self.services
            .extension(op.clone())
            .map_err(|e| self.error(node, e))?;
        if self.workspace.native_services {
            return self.native_service(node, node.arguments(), &op, declaration, capture);
        }
        self.services.core.insert("json");
        self.service_call(node, node.arguments(), &op.service, capture)
    }

    // Only the actual call and reply validation are captured. Evaluating
    // arguments can itself throw, and must not be retried or relabelled.
    pub(super) fn service_outcome(
        &mut self,
        wrapper: Ast,
        service: &str,
        request: &str,
        decode: &str,
    ) -> Result<String> {
        let promise = self.checker.get_type_at_location(wrapper);
        let result = self.awaited(promise, wrapper)?;
        let id = self.record(result, wrapper)?;
        let error = self.field_type(result, "error", wrapper)?;
        let error = self
            .optional_inner(error)
            .ok_or_else(|| self.error(wrapper, "expected an optional ServiceFailure"))?;
        let err = self.record(error, wrapper)?;
        let (success, failure) = if self
            .checker
            .get_property_of_type_exported(result, "value")
            .is_some()
        {
            ("f_value: Some(value),", "f_value: None,")
        } else {
            ("", "")
        };
        Ok(format!(
            r#"match ({request}).and_then(|reply| {{
            (|| -> sdk::Result<_> {{ Ok({decode}) }})().map_err(sdk::ServiceFailure::Decode)
        }}) {{
            Ok(value) => Record{id} {{ f_ok: true, {success} f_error: None }},
            Err(failure) => {{
                let (kind, message, code) = failure.parts();
                Record{id} {{ f_ok: false, {failure} f_error: Some(Record{err} {{
                    f_operation: String::from({service:?}), f_kind: String::from(kind),
                    f_message: message, f_code: code.map(f64::from)
                }}) }}
            }}
        }}"#
        ))
    }

    fn service_call(
        &mut self,
        node: Ast,
        args: &[Ast],
        op: &str,
        capture: Option<Ast>,
    ) -> Result<String> {
        let promise = self.checker.get_type_at_location(node);
        let ty = self.awaited(promise, node)?;
        let decode = if self.kind(ty) == ValueKind::Void {
            "()".to_owned()
        } else {
            self.decode_json(ty, "&reply", node, false)?
        };
        // Emit the same bytes as JSON.stringify([args...]) without a
        // temporary Value tree or a second number serializer on the MCU.
        let mut out = String::from("{ let mut json = String::new(); ");
        self.write_json_array(args, &mut out)?;
        if let Some(wrapper) = capture {
            let request =
                format!("sdk::Host::request_json_detailed(sdk.host, {op:?}, &json).await");
            out.push_str(&self.service_outcome(wrapper, op, &request, &decode)?);
            out.push('}');
        } else {
            out.push_str(&format!(
                "let reply=sdk.request_json(String::from({op:?}), json).await?; {decode} }}"
            ));
        }
        Ok(out)
    }

    fn write_json_array(&mut self, elements: &[Ast], out: &mut String) -> Result<()> {
        out.push_str("json.push('['); ");
        for (i, &value) in elements.iter().enumerate() {
            if i != 0 {
                out.push_str("json.push(','); ");
            }
            if !self.write_nullish(value, None, out)? {
                self.write_json(value, out)?;
            }
        }
        out.push_str("json.push(']'); ");
        Ok(())
    }

    // Only field and array positions admit undefined. The former omit the
    // key, the latter serialize a null. A standalone undefined is not JSON.
    fn write_nullish(&mut self, node: Ast, prefix: Option<&str>, out: &mut String) -> Result<bool> {
        let ty = self.checker.get_type_at_location(node);
        let Some((shape, value)) = self.optional_operand(node)? else {
            if ty.flags().contains(tsrs_checker::TypeFlags::Undefined) {
                let effect = self.expression(node)?;
                out.push_str(&format!("let _ = {effect}; "));
                if prefix.is_none() {
                    out.push_str(r#"json.push_str("null"); "#);
                }
                return Ok(true);
            }
            return Ok(false);
        };
        let writer = match self.kind(shape.inner) {
            ValueKind::Number => "json_number",
            ValueKind::Bool => "string",
            ValueKind::Text => "json_string",
            _ => return Err(self.error(node, "JSON optional values must be scalars")),
        };
        let field = prefix.unwrap_or("");
        let present = format!("json.push_str(&sdk::{writer}(v));");
        let missing = if shape.undefined && prefix.is_some() {
            String::new()
        } else {
            format!(r#"{field}json.push_str("null");"#)
        };
        let content = if shape.mixed() {
            format!(r#"match v {{ Some(v) => {{ {present} }}, None => json.push_str("null") }}"#)
        } else {
            present
        };
        out.push_str(&format!(
            "match {value} {{ Some(v) => {{ {field}{content} }}, None => {{ {missing} }} }} "
        ));
        Ok(true)
    }

    // Supported object keys are non-index identifiers, so JS enumeration
    // order is source order. A serde_json::Map would sort those keys.
    fn write_json(&mut self, node: Ast, out: &mut String) -> Result<()> {
        let node = unparenthesized(node);
        match node.kind() {
            Kind::NullKeyword => out.push_str(r#"json.push_str("null"); "#),
            Kind::ArrayLiteralExpression => self.write_json_array(node.elements(), out)?,
            Kind::ObjectLiteralExpression => {
                out.push_str("{ json.push('{'); let start = json.len(); ");
                for &item in node.properties() {
                    let Some(key) = property(item) else {
                        return Err(self.error(item, "JSON requires named fields"));
                    };
                    let field = format!(
                        r#"if json.len() != start {{ json.push(','); }} json.push_str("\"{key}\":"); "#
                    );
                    let value = match item.kind() {
                        Kind::PropertyAssignment => item.as_property_assignment().initializer(),
                        Kind::ShorthandPropertyAssignment => item.name().unwrap(),
                        _ => return Err(self.error(item, "JSON requires named data fields")),
                    };
                    if !self.write_nullish(value, Some(&field), out)? {
                        out.push_str(&field);
                        self.write_json(value, out)?;
                    }
                }
                out.push_str("json.push('}'); } ");
            }
            _ => {
                let function = match self.kind_at(node) {
                    ValueKind::Number => "json_number",
                    ValueKind::Null => {
                        let value = self.expression(node)?;
                        out.push_str(&format!(r#"let _ = {value}; json.push_str("null"); "#));
                        return Ok(());
                    }
                    ValueKind::Array => {
                        let ty = self.checker.get_type_at_location(node);
                        let item = self.array_item(ty, node)?;
                        if self.kind(item) != ValueKind::Number {
                            return Err(
                                self.error(node, "JSON array variables must contain numbers")
                            );
                        }
                        let value = self.expression(node)?;
                        out.push_str(&format!("sdk::json_numbers(&mut json, {value}); "));
                        return Ok(());
                    }
                    ValueKind::Bool => "string",
                    ValueKind::Text => "json_string",
                    _ => {
                        return Err(
                            self.error(node, "JSON supports scalar values and plain literals")
                        );
                    }
                };
                let value = self.expression(node)?;
                out.push_str(&format!("json.push_str(&sdk::{function}({value})); "));
            }
        }
        Ok(())
    }

    fn decode_json(&mut self, ty: P<Type>, json: &str, node: Ast, local: bool) -> Result<String> {
        // The decoder checks JSON primitives, not literal values. Reject narrow
        // types at every depth rather than trust an unchecked host response.
        let kind = self.kind(ty);
        if kind.scalar()
            && ty != self.checker.get_number_type()
            && ty != self.checker.get_boolean_type()
            && ty != self.checker.get_string_type()
        {
            return Err(self.error(
                node,
                "JSON replies require broad primitive types, not literal types",
            ));
        }
        Ok(match kind {
            ValueKind::Optional if local => {
                let shape = self.maybe(ty).unwrap();
                // Boolean is a union of two literals. Decode the whole
                // non-nullish type, never just its first literal member.
                let present = self.checker.get_non_nullable_type(ty);
                let inner = self.decode_json(present, json, node, local)?;
                let some = shape.wrap(inner);
                if shape.null {
                    let none = if shape.mixed() { "Some(None)" } else { "None" };
                    format!("if ({json}).is_null() {{ {none} }} else {{ {some} }}")
                } else {
                    some
                }
            }
            ValueKind::Number => format!("sdk::decode_number({json})?"),
            ValueKind::Bool => format!("sdk::decode_boolean({json})?"),
            ValueKind::Text => format!("sdk::decode_string({json})?"),
            ValueKind::Array => {
                let value = self.array_item(ty, node)?;
                let inner = self.decode_json(value, "item", node, local)?;
                format!("sdk::decode_array({json}, |item| Ok({inner}))?")
            }
            ValueKind::Record => {
                let record = self.record(ty, node)?;
                let mut fields = Vec::new();
                for &symbol in self.checker.get_properties_of_type_exported(ty) {
                    let name = symbol.name();
                    let optional = symbol.flags().contains(SymbolFlags::Optional);
                    if optional && !local {
                        return Err(self.error(node, "JSON fields must be required"));
                    }
                    let field = self.field_type(ty, name, node)?;
                    let decode = self.decode_json(field, "item", node, local)?;
                    if self.records[record].presence.contains(name) {
                        fields.push(format!("has_{name}: object.contains_key({name:?})"));
                    }
                    let value = if optional {
                        format!(
                            "match object.get({name:?}) {{ Some(item) => {decode}, None => None }}"
                        )
                    } else {
                        format!(
                            r#"{{ let item = object.get({name:?}).ok_or("missing JSON field {name}")?; {decode} }}"#
                        )
                    };
                    fields.push(format!("f_{name}: {value}"));
                }
                format!(
                    r#"{{ let object = ({json}).as_object().ok_or("expected a JSON object")?; Record{record} {{ {} }} }}"#,
                    fields.join(", ")
                )
            }
            _ => return Err(self.error(node, "unsupported JSON result type")),
        })
    }
}
