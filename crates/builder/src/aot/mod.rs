//! Lower a checked TypeScript entry to Rust against the portable Runtime.
use crate::BuildOptions;
use crate::{
    frontend::location,
    workspace::{RustModule, SdkCapability, Workspace},
    Result,
};
use std::path::{Path, PathBuf};
mod bindings;
mod calls;
mod color;
mod control;
mod device;
mod errors;
mod index;
mod integers;
mod jsx;
mod modules;
mod native_service;
mod numeric;
mod optional;
mod reactive;
mod rust;
mod theme;
mod values;

use std::collections::{BTreeSet, HashMap, HashSet};
use tsrs_ast::{
    self as ast, Kind, ModifierFlags, Node, NodeFlags, SourceFile, Symbol, SymbolFlags,
};
use tsrs_checker::{Checker, SignatureKind, Type, TypeFlags};
use tsrs_compiler::Program;
use tsrs_core::P;

type Ast = P<Node>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ValueKind {
    Number,
    F32,
    U32,
    F32Buffer,
    Bool,
    Text,
    Void,
    Array,
    Set,
    Map,
    Random,
    Screen,
    Frame,
    ViewNode,
    MountedView,
    Record,
    Optional,
    Null,
    Unsupported,
}

impl ValueKind {
    fn scalar(self) -> bool {
        matches!(self, Self::Number | Self::Bool | Self::Text)
    }

    fn is_copy(self) -> bool {
        matches!(self, Self::Number | Self::F32 | Self::U32 | Self::Bool)
    }
}

#[derive(Clone, Copy)]
enum Storage {
    Value,
    // A view action is valid only during its synchronous callback.
    Action,
    Cell,
    RefCell,
    Caught,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClosureKind {
    Ordinary,
    ArrayFrom,
    ViewAction,
}

struct Binding {
    name: String,
    storage: Storage,
}

struct Record {
    // Only x?: T | undefined needs a separate own-key bit.
    presence: BTreeSet<String>,
    fields: Vec<(String, String)>,
}

// Whether a projection needs a revision is only known after lowering its
// consumers. Resolve the declaration when closing its lexical body.
enum Line {
    Rust(String),
    Projection(Box<reactive::Projection>),
    Tracker(P<Symbol>),
}

struct Lower<'a> {
    file: P<SourceFile>,
    checker: &'a mut Checker,
    workspace: &'a Workspace,
    sdk_types: HashMap<P<Symbol>, ValueKind>,
    imports: HashMap<P<Symbol>, &'static str>,
    extension_imports: HashMap<P<Symbol>, (crate::extensions::Operation, Ast)>,
    rust_imports: HashMap<P<Symbol>, rust::RustFunction>,
    used_rust_modules: BTreeSet<String>,
    services: crate::services::Dependencies,
    scenes: bool,
    drawing: bool,
    bindings: HashMap<P<Symbol>, Binding>,
    integers: Vec<(P<Symbol>, integers::Bounds)>,
    functions: HashMap<P<Symbol>, Ast>,
    graphics: HashMap<P<Symbol>, jsx::Graphics>,
    reactive: HashMap<P<Symbol>, reactive::Reactive>,
    getter_owner: Option<P<Symbol>>,
    observed: HashSet<String>,
    aliases: HashMap<P<Symbol>, P<Symbol>>,
    catching: Option<control::Boundary>,
    needs_return_guard: bool,
    asynchronous: bool,
    return_type: Option<P<Type>>,
    records: Vec<Record>,
    resolving: HashSet<P<Type>>,
    layout_fields: usize,
    body: Vec<Line>,
    indent: usize,
    next_name: usize,
}

pub(crate) struct Lowered {
    pub source: String,
    pub scenes: bool,
    pub services: crate::services::Dependencies,
    pub rust_modules: Vec<RustModule>,
}

pub(crate) fn lower(
    file: P<SourceFile>,
    checker: &mut Checker,
    workspace: &Workspace,
    program: &Program,
) -> Result<Lowered> {
    let mut sdk_types = HashMap::new();
    for (&capability, specifier) in &workspace.sdk_capabilities {
        let path = &workspace.modules[specifier];
        let Some(module) = program
            .get_source_file(&path.to_string_lossy())
            .and_then(|file| file.as_node().symbol())
        else {
            continue;
        };
        for symbol in checker.get_exports_of_module_exported(module) {
            if let Some(kind) = capability.value_kind(symbol.name()) {
                sdk_types.insert(checker.skip_alias(symbol), kind);
            }
        }
    }
    Lower {
        file,
        checker,
        workspace,
        sdk_types,
        imports: HashMap::new(),
        extension_imports: HashMap::new(),
        rust_imports: HashMap::new(),
        used_rust_modules: BTreeSet::new(),
        services: crate::services::Dependencies::default(),
        scenes: false,
        drawing: false,
        bindings: HashMap::new(),
        integers: Vec::new(),
        functions: HashMap::new(),
        graphics: HashMap::new(),
        reactive: HashMap::new(),
        getter_owner: None,
        observed: HashSet::new(),
        aliases: HashMap::new(),
        catching: None,
        needs_return_guard: false,
        asynchronous: false,
        return_type: None,
        records: Vec::new(),
        resolving: HashSet::new(),
        layout_fields: 0,
        body: Vec::new(),
        indent: 0,
        next_name: 0,
    }
    .module()
}

impl Lower<'_> {
    fn module(mut self) -> Result<Lowered> {
        let statements = self.file.as_node().statements();
        let mut exports = statements.iter().copied().filter(|node| {
            node.modifier_flags().intersects(ModifierFlags::Export)
                || matches!(
                    node.kind(),
                    Kind::ExportDeclaration | Kind::ExportAssignment
                )
        });
        let Some(main) = exports.next() else {
            return Err(self.error(self.file.as_node(), "export function main() is required"));
        };
        if exports.next().is_some()
            || main.kind() != Kind::FunctionDeclaration
            || main.modifier_flags().intersects(ModifierFlags::Default)
            || main.name().is_none_or(|name| name.text() != "main")
            || !main.parameters().is_empty()
            || !main.type_parameters().is_empty()
            || main.as_function_declaration().asterisk_token().is_some()
        {
            return Err(self.error(
                main,
                "requires one named export, function main() with no parameters",
            ));
        }
        let body = main
            .body()
            .ok_or_else(|| self.error(main, "main requires a body"))?;
        let mut result = self.function_result(main);
        if main.modifier_flags().intersects(ModifierFlags::Async) {
            result = self
                .checker
                .get_awaited_type_exported(result)
                .ok_or_else(|| self.error(main, "cannot resolve main's Promise result"))?;
        }
        let kind = self.kind(result);
        if !matches!(kind, ValueKind::Number | ValueKind::Void) {
            return Err(self.error(
                main,
                "main must return void, number, or a Promise of one of them",
            ));
        }

        self.return_type = Some(result);
        let result = self.rust_type(result, main)?;
        let host = if self.workspace.native_services {
            "crate::services::Host"
        } else {
            "sdk::Host"
        };
        self.line(format!(
            "pub async fn main<H: {host}>(sdk: &sdk::Context<'_, H>) -> sdk::Result<{result}> {{"
        ));
        self.indent += 1;
        self.declarations(main)?;
        // The host always polls a future. A synchronous TS entry, however,
        // never suspends, so its try scopes need no nested async state.
        self.asynchronous = main.modifier_flags().intersects(ModifierFlags::Async);
        self.block(body)?;
        self.function_end(kind);
        self.indent -= 1;
        self.line("}");

        let mut source = String::from("// Generated from checked TypeScript. Edit the TypeScript source.\nuse super::sdk;\nuse alloc::string::String;\n");
        for (index, record) in self.records.iter().enumerate() {
            use std::fmt::Write;
            writeln!(source, "#[derive(Clone)]\nstruct Record{index} {{").unwrap();
            for name in &record.presence {
                writeln!(source, "    has_{name}: bool,").unwrap();
            }
            for (name, ty) in &record.fields {
                writeln!(source, "    f_{name}: {ty},").unwrap();
            }
            source.push_str("}\n");
        }
        source.push_str(&self.finish_body(0));
        source.push('\n');
        let rust_modules = self
            .used_rust_modules
            .iter()
            .map(|name| self.workspace.rust_modules[name].clone())
            .collect();
        Ok(Lowered {
            services: self.services,
            scenes: self.scenes,
            source,
            rust_modules,
        })
    }

    fn error(&self, node: Ast, message: impl std::fmt::Display) -> String {
        let file = ast::get_source_file_of_node(node).unwrap_or(self.file);
        let start = tsrs_scanner::get_token_pos_of_node(node, file, false);
        format!("{}: EmbedTS AOT {message}", location(&file, start))
    }

    fn line(&mut self, line: impl AsRef<str>) {
        self.body.push(Line::Rust(format!(
            "{}{}",
            "    ".repeat(self.indent),
            line.as_ref()
        )));
    }

    fn finish_body(&mut self, start: usize) -> String {
        self.body
            .drain(start..)
            .map(|line| match line {
                Line::Rust(code) => code,
                Line::Projection(plan) => plan.emit(&self.observed),
                Line::Tracker(id) => match &self.reactive[&id] {
                    reactive::Reactive::Tracker(Some(_)) => format!(
                        "let {} = core::cell::Cell::new(None);",
                        self.bindings[&id].name
                    ),
                    _ => String::new(),
                },
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn symbol(&mut self, node: Ast) -> Result<P<Symbol>> {
        let symbol = if let Some(prop) = node
            .parent()
            .filter(|n| n.kind() == Kind::ShorthandPropertyAssignment)
        {
            self.checker
                .get_shorthand_assignment_value_symbol(Some(prop))
        } else {
            self.checker.get_symbol_at_location_exported(node)
        }
        .ok_or_else(|| self.error(node, "cannot resolve this identifier"))?;
        Ok(self.aliases.get(&symbol).copied().unwrap_or(symbol))
    }

    fn global(&mut self, node: Ast, name: &str) -> bool {
        node.kind() == Kind::Identifier
            && node.text() == name
            && self
                .checker
                .get_symbol_at_location_exported(node)
                .and_then(|symbol| symbol.value_declaration())
                .and_then(ast::get_source_file_of_node)
                .is_some_and(|file| file.file_name().ends_with(".d.ts"))
    }

    fn import(&mut self, node: Ast) -> Result<()> {
        let declaration = node.as_import_declaration();
        let Some(clause_node) = declaration.import_clause() else {
            return Err(self.error(node, "requires named imports"));
        };
        let clause = clause_node.as_import_clause();
        let module = declaration.module_specifier().text();
        let bindings = clause
            .named_bindings()
            .filter(|node| node.kind() == Kind::NamedImports);
        let Some(bindings) =
            bindings.filter(|_| clause.name().is_none() && declaration.attributes().is_none())
        else {
            return Err(self.error(node, "requires named imports"));
        };
        if self.workspace.rust_modules.contains_key(module) {
            return self.rust_imports(module, bindings, clause_node.is_type_only());
        }
        if !self.workspace.modules.contains_key(module) {
            return Err(self.error(node, format!("unsupported import {module:?}")));
        }
        for &item in bindings.elements() {
            let import = item.as_import_specifier();
            let original = import.property_name().unwrap_or(import.name()).text();
            let symbol = self.symbol(import.name())?;
            if let Some(functions) = self.workspace.extensions.get(module) {
                if clause_node.is_type_only() || item.is_type_only() {
                    continue;
                }
                let operation = functions.get(original).ok_or_else(|| {
                    self.error(
                        item,
                        format!("undeclared extension operation {module}::{original}"),
                    )
                })?;
                let declaration = self.validate_operation(import.name(), module)?;
                self.extension_imports
                    .insert(symbol, (operation.clone(), declaration));
                continue;
            }
            let supported =
                self.workspace
                    .sdk_capabilities
                    .iter()
                    .any(|(&capability, specifier)| {
                        specifier == module
                            && (capability.imports().contains(&original)
                                || (capability == SdkCapability::Device
                                    && device::operation(original).is_some()))
                    });
            if !supported {
                return Err(self.error(
                    item,
                    format!("unsupported SDK import {original:?} from {module:?}"),
                ));
            }
            self.imports.insert(symbol, original);
        }
        Ok(())
    }

    fn kind(&self, ty: P<Type>) -> ValueKind {
        let flags = ty.flags();
        if flags.intersects(TypeFlags::NumberLike) {
            ValueKind::Number
        } else if flags.intersects(TypeFlags::BooleanLike) {
            ValueKind::Bool
        } else if flags.intersects(TypeFlags::StringLike) {
            ValueKind::Text
        } else if flags.contains(TypeFlags::Null) {
            ValueKind::Null
        } else if flags.intersects(TypeFlags::Void | TypeFlags::Undefined) {
            ValueKind::Void
        } else if flags.contains(TypeFlags::Union) {
            if self.optional_inner(ty).is_some() {
                return ValueKind::Optional;
            }
            let mut kinds = ty.types().iter().map(|&ty| self.kind(ty));
            let first = kinds.next().unwrap_or(ValueKind::Unsupported);
            if (first.scalar() || matches!(first, ValueKind::ViewNode | ValueKind::MountedView))
                && kinds.all(|kind| kind == first)
            {
                first
            } else {
                ValueKind::Unsupported
            }
        } else if self.checker.is_array_type_exported(ty) {
            ValueKind::Array
        } else if flags.intersects(TypeFlags::Object) {
            let Some(symbol) = ty.symbol() else {
                return ValueKind::Record;
            };
            self.sdk_types.get(&symbol).copied().unwrap_or_else(|| {
                // A product can use Map/Set as a local record name.
                // Only built-in collection declarations have a global constructor.
                if matches!(symbol.name(), "Map" | "Set")
                    && symbol
                        .value_declaration()
                        .and_then(ast::get_source_file_of_node)
                        .is_some_and(|file| file.file_name().ends_with(".d.ts"))
                {
                    if symbol.name() == "Map" {
                        ValueKind::Map
                    } else {
                        ValueKind::Set
                    }
                } else {
                    ValueKind::Record
                }
            })
        } else {
            ValueKind::Unsupported
        }
    }

    fn kind_at(&mut self, node: Ast) -> ValueKind {
        let ty = self.checker.get_type_at_location(node);
        self.kind(ty)
    }

    fn array_item(&mut self, ty: P<Type>, node: Ast) -> Result<P<Type>> {
        self.checker
            .get_type_arguments_exported(ty)
            .first()
            .copied()
            .ok_or_else(|| self.error(node, "cannot resolve array element type"))
    }

    fn rust_type(&mut self, ty: P<Type>, node: Ast) -> Result<String> {
        let name = match self.kind(ty) {
            ValueKind::Number => "f64",
            ValueKind::F32 => "f32",
            ValueKind::U32 => "u32",
            ValueKind::F32Buffer => "sdk::Array<f32>",
            ValueKind::Bool => "bool",
            ValueKind::Text => "String",
            ValueKind::Void | ValueKind::Null => "()",
            ValueKind::Random => "sdk::Random",
            ValueKind::ViewNode => "sdk::view::Node",
            ValueKind::MountedView => "sdk::view::Mounted",
            ValueKind::Array => {
                self.check_layout(node, 0)?;
                if !self.resolving.insert(ty) {
                    return Err(self.error(node, "recursive array types are unsupported"));
                }
                let element = self.array_item(ty, node)?;
                let item = self.rust_type(element, node)?;
                self.resolving.remove(&ty);
                return Ok(format!("sdk::Array<{item}>"));
            }
            ValueKind::Map | ValueKind::Set => {
                let key = self.array_item(ty, node)?;
                let map = self.kind(ty) == ValueKind::Map;
                let key = match self.kind(key) {
                    ValueKind::Text => "String",
                    ValueKind::Number => "u64",
                    ValueKind::Bool => "bool",
                    _ if map => {
                        return Err(self.error(node, "Map requires string, number or boolean keys"))
                    }
                    _ => {
                        return Err(
                            self.error(node, "Set requires string, number or boolean elements")
                        )
                    }
                };
                if map {
                    let value = self.map_value(ty, node)?;
                    let value = self.rust_type(value, node)?;
                    return Ok(format!("sdk::Map<{key}, {value}>"));
                }
                return Ok(format!("sdk::Set<{key}>"));
            }
            ValueKind::Optional => {
                let shape = self.maybe(ty).unwrap();
                return Ok(shape.native(&self.rust_type(shape.inner, node)?));
            }
            ValueKind::Record => return Ok(format!("Record{}", self.record(ty, node)?)),
            _ => {
                let label = self.checker.type_to_string_exported(ty);
                return Err(self.error(node, format!("cannot represent type {label}")));
            }
        };
        Ok(name.to_owned())
    }

    fn map_value(&mut self, ty: P<Type>, node: Ast) -> Result<P<Type>> {
        self.checker
            .get_type_arguments_exported(ty)
            .get(1)
            .copied()
            .filter(|&t| self.kind(t).scalar())
            .ok_or_else(|| self.error(node, "Map requires string, number or boolean values"))
    }

    // Count the expanded layout, not just unique names: a shallow DAG can
    // still double its inline fields at each level. This is not a stack budget.
    fn check_layout(&mut self, node: Ast, fields: usize) -> Result<()> {
        if self.resolving.is_empty() {
            self.layout_fields = 0;
        }
        if self.resolving.len() >= 32 {
            return Err(self.error(node, "data layout exceeds 32 nested records or arrays"));
        }
        self.layout_fields += fields;
        if self.layout_fields > 1024 {
            return Err(self.error(node, "data layout exceeds 1024 expanded fields"));
        }
        Ok(())
    }

    fn record(&mut self, ty: P<Type>, node: Ast) -> Result<usize> {
        let props = self.checker.get_properties_of_type_exported(ty);
        self.check_layout(node, props.len())?;
        if !self.resolving.insert(ty) {
            return Err(self.error(node, "recursive value records are unsupported"));
        }
        if props.is_empty()
            || !self
                .checker
                .get_signatures_of_type_exported(ty, SignatureKind::Call)
                .is_empty()
        {
            return Err(self.error(node, "expected a nonempty record of data fields"));
        }
        let mut fields = Vec::new();
        let mut presence = BTreeSet::new();
        for &symbol in props {
            let name = symbol.name();
            if !field_name(name) {
                return Err(self.error(node, "records require simple named fields"));
            }
            if symbol.flags().contains(SymbolFlags::Optional) {
                let actual = self.checker.get_non_missing_type_of_symbol_exported(symbol);
                if self.maybe(actual).is_some_and(|m| m.undefined) {
                    presence.insert(name.to_owned());
                }
            }
            let ty = self.field_type(ty, name, node)?;
            if symbol.flags().intersects(SymbolFlags::Optional)
                && self.kind(ty) != ValueKind::Optional
            {
                return Err(self.error(node, "unsupported optional field type"));
            }
            if matches!(
                self.kind(ty),
                ValueKind::Random | ValueKind::Screen | ValueKind::Frame
            ) {
                return Err(self.error(node, "record fields cannot be SDK handles"));
            }
            fields.push((name.to_owned(), self.rust_type(ty, node)?));
        }
        self.resolving.remove(&ty);
        fields.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some(index) = self
            .records
            .iter()
            .position(|record| record.fields == fields && record.presence == presence)
        {
            return Ok(index);
        }
        let index = self.records.len();
        self.records.push(Record { fields, presence });
        Ok(index)
    }

    fn bind(&mut self, node: Ast, storage: Storage) -> Result<(P<Symbol>, String)> {
        if node.kind() != Kind::Identifier {
            return Err(self.error(node, "destructuring is unsupported"));
        }
        let symbol = self.symbol(node)?;
        let label: String = node
            .text()
            .chars()
            .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '_' })
            .collect();
        let name = format!("v{}_{}", self.next_name, label);
        self.next_name += 1;
        self.bindings.insert(
            symbol,
            Binding {
                name: name.clone(),
                storage,
            },
        );
        Ok((symbol, name))
    }

    fn local(&mut self, node: Ast, symbol: P<Symbol>) -> Result<String> {
        let value = self.local_value(node, symbol)?;
        let declared = self.checker.get_type_of_symbol_exported(symbol);
        self.narrowed(node, declared, value)
    }

    fn local_value(&mut self, node: Ast, symbol: P<Symbol>) -> Result<String> {
        if self.graphics.contains_key(&symbol) {
            return Err(self.error(node, "graphics components can only be drawn as JSX"));
        }
        if matches!(
            self.reactive.get(&symbol),
            Some(reactive::Reactive::Fields(_))
        ) {
            return Err(self.error(node, "read or assign reactive fields directly"));
        }
        if matches!(
            self.reactive.get(&symbol),
            Some(reactive::Reactive::Tracker(_))
        ) {
            return Err(self.error(
                node,
                "call the change tracker directly; handles cannot escape",
            ));
        }
        if self.reactive.contains_key(&symbol) {
            return Err(self.error(
                node,
                "read a signal with get() or call a computed value directly; handles cannot escape",
            ));
        }
        let kind = self.kind_at(node);
        if kind == ValueKind::Frame {
            return Err(self.error(node, "Frame cannot escape its synchronous drawing scope"));
        }
        let binding = self
            .bindings
            .get(&symbol)
            .ok_or_else(|| self.error(node, format!("unsupported identifier {}", node.text())))?;
        let name = &binding.name;
        let value =
            match binding.storage {
                Storage::Cell => format!("{name}.get()"),
                // A read yields an owned JS value. End the borrow before evaluating
                // the next operand, a callback, or even a for-of loop body.
                Storage::RefCell => format!("{{ let value = {name}.borrow().clone(); value }}"),
                Storage::Action => format!("String::from({name})"),
                Storage::Caught => return Err(self.error(
                    node,
                    "use String(error), narrow with instanceof Error, or rethrow the caught error",
                )),
                Storage::Value if kind.is_copy() => name.clone(),
                Storage::Value => format!("{name}.clone()"),
            };
        Ok(value)
    }

    fn immutable_binding(&mut self, node: Ast) -> Option<&Binding> {
        let node = unparenthesized(node);
        if node.kind() != Kind::Identifier {
            return None;
        }
        let symbol = self.symbol(node).ok()?;
        if self.reactive.contains_key(&symbol) || self.graphics.contains_key(&symbol) {
            return None;
        }
        let declared = self.checker.get_type_of_symbol_exported(symbol);
        if self.optional_inner(declared).is_some() {
            return None;
        }
        self.bindings
            .get(&symbol)
            .filter(|binding| matches!(binding.storage, Storage::Value | Storage::Action))
    }

    fn immutable_local(&mut self, node: Ast) -> Option<String> {
        let binding = self.immutable_binding(node)?;
        matches!(binding.storage, Storage::Value).then(|| binding.name.clone())
    }

    // None falls back to normal expression lowering. In particular, never hold
    // a RefCell borrow while evaluating an operand that can replace its value.
    fn text_ref(&mut self, node: Ast) -> Option<String> {
        let node = unparenthesized(node);
        match node.kind() {
            Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral => {
                Some(format!("{:?}", node.text()))
            }
            Kind::Identifier => {
                let binding = self.immutable_binding(node)?;
                Some(if matches!(binding.storage, Storage::Action) {
                    binding.name.clone()
                } else {
                    format!("{}.as_str()", binding.name)
                })
            }
            _ => None,
        }
    }

    fn truth(&self, value: &str, kind: ValueKind, node: Ast) -> Result<String> {
        Ok(match kind {
            ValueKind::Bool => format!("({value})"),
            ValueKind::Number => format!("sdk::truth_number({value})"),
            ValueKind::Text => format!("!({value}).is_empty()"),
            ValueKind::Void | ValueKind::Null => format!("{{ {value}; false }}"),
            ValueKind::Array
            | ValueKind::Record
            | ValueKind::Set
            | ValueKind::Map
            | ValueKind::Random
            | ValueKind::Screen
            | ValueKind::ViewNode
            | ValueKind::MountedView => format!("{{ let _ = {value}; true }}"),
            _ => return Err(self.error(node, "unsupported truthiness test")),
        })
    }

    fn condition(&mut self, node: Ast) -> Result<String> {
        if let Some((shape, value)) = self.optional_operand(node)? {
            let value = shape.flatten(value);
            let test = self.truth("v", self.kind(shape.inner), node)?;
            return Ok(format!(
                "(match {value} {{ Some(v) => {test}, None => false }})"
            ));
        }
        let value = self.expression(node)?;
        let kind = self.kind_at(node);
        self.truth(&value, kind, node)
    }

    fn assignment(&mut self, left: Ast, value: &str, source: Option<P<Type>>) -> Result<String> {
        if let Some(field) = self.writable_field(left)? {
            return Ok(format!(
                "{{ let assigned = {value}; {field}.set(assigned.clone()); assigned }}"
            ));
        }
        if left.kind() != Kind::Identifier {
            return Err(self.error(left, "only let locals support reassignment"));
        }
        let mut stored = String::from("assigned.clone()");
        let symbol = self.symbol(left)?;
        let target = self.checker.get_type_of_symbol_exported(symbol);
        if let Some(source) = source {
            // (narrow = wide) evaluates to wide, not the projected binding.
            stored = self.project(left, stored, source, target)?;
        } else if self.kind(target) == ValueKind::Optional {
            // Increment and compound updates operate on a narrowed scalar.
            stored = self.maybe(target).unwrap().wrap(stored);
        }
        let binding = self
            .bindings
            .get(&symbol)
            .ok_or_else(|| self.error(left, "only let locals support reassignment"))?;
        let update = match binding.storage {
            Storage::Value | Storage::Action | Storage::Caught => {
                return Err(self.error(left, "only let locals support reassignment"))
            }
            Storage::Cell => format!("{}.set(assigned);", binding.name),
            Storage::RefCell => format!("{}.replace({stored});", binding.name),
        };
        Ok(format!("{{ let assigned = {value}; {update} assigned }}"))
    }

    fn binary(&mut self, node: Ast) -> Result<String> {
        use Kind::*;
        if let Some(code) = self.integer_binary(node) {
            return Ok(code);
        }
        let binary = node.as_binary_expression();
        let (left, right, operator) = (binary.left(), binary.right(), binary.operator_token());
        if operator.kind() == InstanceOfKeyword
            && self.global(right, "Error")
            && self.caught_message(left).is_some()
        {
            return Ok("true".into());
        }
        if operator.kind() == InKeyword {
            return self.has_field(left, right);
        }
        if operator.kind() == QuestionQuestionToken {
            return self.coalesce(node, left, right);
        }
        if matches!(
            operator.kind(),
            EqualsEqualsEqualsToken | ExclamationEqualsEqualsToken
        ) {
            let equals = operator.kind() == EqualsEqualsEqualsToken;
            for (tag, input) in [(left, right), (right, left)] {
                let null = unparenthesized(tag).kind() == NullKeyword;
                if null || self.undefined_literal(tag) {
                    return self.absence_test(input, null, equals);
                }
            }
            if self.kind_at(left) == ValueKind::Text && self.kind_at(right) == ValueKind::Text {
                if let (Some(lhs), Some(rhs)) = (self.text_ref(left), self.text_ref(right)) {
                    let token = if equals { "==" } else { "!=" };
                    return Ok(format!("({lhs} {token} {rhs})"));
                }
            }
        }
        let target = index::assignment_target(left);
        if target.kind() == ElementAccessExpression
            && (operator.kind() == EqualsToken || index::is_update(operator.kind()))
        {
            return self.write_element(target, operator.kind(), Some(right), true);
        }
        let kind = self.kind_at(left);
        let other = self.kind_at(right);
        if operator.kind() == EqualsToken {
            if left.kind() == Identifier {
                let symbol = self.symbol(left)?;
                let declared = self.checker.get_type_of_symbol_exported(symbol);
                if let Some(inner) = self.optional_inner(declared) {
                    let source = self.checker.get_type_at_location(right);
                    let (value, input) = if other == ValueKind::Array {
                        (self.expression_as(right, inner)?, inner)
                    } else {
                        (self.expression(right)?, source)
                    };
                    return self.assignment(left, &value, Some(input));
                }
            }
            if kind == ValueKind::Record
                && other == ValueKind::Record
                && unparenthesized(right).kind() != ObjectLiteralExpression
            {
                let source = self.checker.get_type_at_location(right);
                let rhs = self.expression(right)?;
                return self.assignment(left, &rhs, Some(source));
            }
            let target = self.checker.get_type_at_location(left);
            let rhs = self.expression_as(right, target)?;
            return self.assignment(left, &rhs, None);
        }
        let rhs = self.expression(right)?;

        let lhs = self.expression(left)?;
        let both_numbers = kind == ValueKind::Number && other == ValueKind::Number;
        let same_scalar = kind == other && kind.scalar();
        let token = match operator.kind() {
            PlusToken
                if self.kind_at(node) == ValueKind::Text && kind.scalar() && other.scalar() =>
            {
                return Ok(format!("sdk::join({lhs}, {rhs})"));
            }
            BarBarToken | AmpersandAmpersandToken if same_scalar => {
                let test = self.truth("left", kind, left)?;
                let (yes, no) = if operator.kind() == BarBarToken {
                    ("left", rhs.as_str())
                } else {
                    (rhs.as_str(), "left")
                };
                return Ok(format!(
                    "{{ let left = {lhs}; if {test} {{ {yes} }} else {{ {no} }} }}"
                ));
            }
            PlusEqualsToken if kind == ValueKind::Text && other.scalar() => {
                return self.assignment(left, &format!("sdk::join({lhs}, {rhs})"), None);
            }
            op if both_numbers && index::is_update(op) => {
                return self.assignment(left, &index::numeric_update(op, &lhs, &rhs), None);
            }
            PlusToken if both_numbers => "+",
            MinusToken if both_numbers => "-",
            AsteriskToken if both_numbers => "*",
            SlashToken if both_numbers => "/",
            PercentToken if both_numbers => return Ok(format!("sdk::remainder({lhs}, {rhs})")),
            EqualsEqualsEqualsToken if same_scalar => "==",
            ExclamationEqualsEqualsToken if same_scalar => "!=",
            LessThanToken if both_numbers => "<",
            GreaterThanToken if both_numbers => ">",
            LessThanEqualsToken if both_numbers => "<=",
            GreaterThanEqualsToken if both_numbers => ">=",
            _ => {
                return Err(self.error(
                    operator,
                    format!("unsupported operator {:?}", operator.kind()),
                ))
            }
        };
        Ok(format!("({lhs} {token} {rhs})"))
    }

    fn unary(&mut self, operand: Ast, operator: Kind, prefix: bool) -> Result<String> {
        use Kind::*;
        let kind = self.kind_at(operand);
        match operator {
            ExclamationToken => Ok(format!("(!{})", self.condition(operand)?)),
            MinusToken | PlusToken if kind == ValueKind::Number => {
                let operator = if operator == MinusToken { "-" } else { "" };
                Ok(format!("({operator}({}))", self.expression(operand)?))
            }
            PlusPlusToken | MinusMinusToken if kind == ValueKind::Number => {
                let target = index::assignment_target(operand);
                if target.kind() == ElementAccessExpression {
                    return self.write_element(target, operator, None, prefix);
                }
                let value = self.expression(operand)?;
                let op = if operator == PlusPlusToken { "+" } else { "-" };
                let updated = self.assignment(operand, &format!("previous {op} 1.0_f64"), None)?;
                let result = if prefix {
                    updated
                } else {
                    format!("let _ = {updated}; previous")
                };
                Ok(format!("{{ let previous = {value}; {result} }}"))
            }
            _ => Err(self.error(operand, "unsupported unary expression")),
        }
    }

    fn expression(&mut self, node: Ast) -> Result<String> {
        use Kind::*;
        if self
            .checker
            .get_type_at_location(node)
            .flags()
            .contains(TypeFlags::Any)
        {
            return Err(self.error(node, "any-valued expressions require a checked type"));
        }
        Ok(match node.kind() {
            JsxElement | JsxSelfClosingElement => self.jsx_view(node)?,
            ParenthesizedExpression => format!(
                "({})",
                self.expression(node.as_parenthesized_expression().expression())?
            ),
            NumericLiteral => {
                let value = node
                    .text()
                    .parse::<f64>()
                    .map_err(|_| self.error(node, "cannot read numeric literal"))?;
                if value.is_infinite() {
                    "f64::INFINITY".into()
                } else {
                    format!("{value:?}_f64")
                }
            }
            StringLiteral | NoSubstitutionTemplateLiteral => {
                format!("String::from({:?})", node.text())
            }
            TrueKeyword => "true".into(),
            FalseKeyword => "false".into(),
            Identifier if self.global(node, "NaN") => "f64::NAN".into(),
            Identifier if self.global(node, "Infinity") => "f64::INFINITY".into(),
            NullKeyword => "()".into(),
            Identifier if self.undefined_literal(node) => "()".into(),
            Identifier => {
                let symbol = self.symbol(node)?;
                self.local(node, symbol)?
            }
            CallExpression => {
                let ty = self.checker.get_type_at_location(node);
                if self.kind(ty) == ValueKind::Array {
                    self.array_call(node, ty)?
                } else {
                    self.call(node, false, false)?
                }
            }
            AwaitExpression => {
                let expression = unparenthesized(node.as_await_expression().expression());
                self.call(expression, true, false)?
            }
            AsExpression => self.cast_json(node)?,
            ArrayLiteralExpression => {
                let ty = self.checker.get_type_at_location(node);
                self.array(node, ty)?
            }
            ObjectLiteralExpression => {
                let ty = self.checker.get_type_at_location(node);
                self.object(node, ty)?
            }
            NonNullExpression => {
                let inner = unparenthesized(node.as_non_null_expression().expression());
                if inner.kind() == ElementAccessExpression {
                    self.read_element(inner, true)?
                } else if let Some((shape, value)) = self.optional_operand(inner)? {
                    Self::require_present(shape.flatten(value))
                } else {
                    self.expression(inner)?
                }
            }
            ElementAccessExpression => self.read_element(node, false)?,
            PropertyAccessExpression => {
                if let Some(field) = self.reactive_field(node) {
                    return Ok(field);
                }
                let access = node.as_property_access_expression();
                let base = access.expression();
                let name = access.name().text();
                if let Some(message) = self.caught_message(base) {
                    return match name {
                        "message" => Ok(format!("{message}.clone()")),
                        "name" => Ok("String::from(\"Error\")".into()),
                        _ => Err(self.error(node, "caught errors expose only name and message")),
                    };
                }
                if node.flags().intersects(NodeFlags::OptionalChain) {
                    return self.optional_property(node, base, name);
                }
                let base_kind = self.kind_at(base);
                if matches!(base_kind, ValueKind::Set | ValueKind::Map) && name == "size" {
                    return Ok(format!("({}).size()", self.expression(base)?));
                }
                if base_kind == ValueKind::F32Buffer && name == "length" {
                    let value = self.buffer_receiver(base)?;
                    return Ok(format!("({value}).len_u32()"));
                }
                if base_kind == ValueKind::Record && field_name(name) {
                    let ty = self.checker.get_type_at_location(base);
                    let field = self.field_type(ty, name, node)?;
                    let read = if let Some(local) = self.immutable_local(base) {
                        let read = format!("{local}.f_{name}");
                        if self.kind(field).is_copy() {
                            read
                        } else {
                            format!("{read}.clone()")
                        }
                    } else {
                        format!("({}).f_{name}", self.expression(base)?)
                    };
                    return self.narrowed(node, field, read);
                }
                if base_kind == ValueKind::Array && name == "length" {
                    if let Some(local) = self.immutable_local(base) {
                        return Ok(format!("{local}.length()"));
                    }
                    format!("({}).length()", self.expression(base)?)
                } else {
                    return Err(self.error(node, "unsupported property access"));
                }
            }
            BinaryExpression => self.binary(node)?,
            PrefixUnaryExpression => {
                let expr = node.as_prefix_unary_expression();
                self.unary(expr.operand(), expr.operator(), true)?
            }
            PostfixUnaryExpression => {
                let expr = node.as_postfix_unary_expression();
                self.unary(expr.operand(), expr.operator(), false)?
            }
            ConditionalExpression => {
                let expr = node.as_conditional_expression();
                let condition = self.condition(expr.condition())?;
                let ty = self.checker.get_type_at_location(node);
                let yes = self.expression_as(expr.when_true(), ty)?;
                let no = self.expression_as(expr.when_false(), ty)?;
                format!("(if {condition} {{ {yes} }} else {{ {no} }})")
            }
            NewExpression => self.construct(node)?,
            TemplateExpression => {
                let value = node.as_template_expression();
                let head = value.head().text();
                let spans = value.template_spans().nodes();
                let mut body = String::new();
                let mut bytes = head.len();
                for &span in spans {
                    let span = span.as_template_span();
                    let kind = self.kind_at(span.expression());
                    if !kind.scalar() {
                        return Err(
                            self.error(span.expression(), "interpolation requires a scalar")
                        );
                    }
                    let tail = span.literal().text();
                    if spans.len() == 1 && head.is_empty() && tail.is_empty() {
                        let item = self.expression(span.expression())?;
                        return Ok(format!("sdk::string({item})"));
                    }
                    let borrowed = if kind == ValueKind::Text {
                        self.text_ref(span.expression())
                    } else {
                        None
                    };
                    if let Some(text) = borrowed {
                        body.push_str(&format!("template.push_str({text}); "));
                    } else {
                        // Evaluate once in source order, before borrowing the output.
                        let item = self.expression(span.expression())?;
                        body.push_str(&format!(
                            "let part = {item}; sdk::StringValue::append_to(part, &mut template); "
                        ));
                    }
                    if !tail.is_empty() {
                        bytes += tail.len();
                        body.push_str(&format!("template.push_str({tail:?}); "));
                    }
                }
                // Reserve the known UTF-8 bytes and a small initial allowance
                // for dynamic values. Longer substitutions grow as needed.
                let capacity = bytes + 8;
                format!("{{ let mut template = String::with_capacity({capacity}); template.push_str({head:?}); {body}template }}")
            }
            _ => return Err(self.error(node, format!("unsupported expression {:?}", node.kind()))),
        })
    }

    fn function_result(&mut self, node: Ast) -> P<Type> {
        let signature = self.checker.get_signature_from_declaration_exported(node);
        self.checker
            .get_return_type_of_signature_exported(signature)
    }

    fn closure(&mut self, node: Ast, kind: ClosureKind, output: Option<P<Type>>) -> Result<String> {
        if self.drawing {
            return Err(self.error(node, "declare callbacks outside a drawing scope"));
        }
        let is_async = node.modifier_flags().intersects(ModifierFlags::Async);
        if (is_async && (kind != ClosureKind::Ordinary || output.is_some()))
            || !node.type_parameters().is_empty()
        {
            return Err(self.error(node, "requires a synchronous, non-generic function"));
        }
        let mut returned = output.unwrap_or_else(|| self.function_result(node));
        if is_async {
            returned = self.awaited(returned, node)?;
        }
        let mut frame = None;
        let mut parameters = Vec::new();
        let prologue = self.body.len();
        let local = node.kind() == Kind::FunctionDeclaration
            || node
                .parent()
                .is_some_and(|p| p.kind() == Kind::VariableDeclaration);
        for (index, &param) in node.parameters().iter().enumerate() {
            let parameter = param.as_parameter_declaration();
            let name = parameter.name();
            let default = parameter.initializer();
            let rest = parameter.dot_dot_dot_token().is_some();
            if !local && (default.is_some() || rest || parameter.question_token().is_some()) {
                return Err(self.error(
                    param,
                    "callback parameters cannot be optional, defaulted or rest",
                ));
            }
            if kind == ClosureKind::ArrayFrom && index == 0 {
                if name.kind() != Kind::Identifier {
                    return Err(self.error(name, "Array.from requires an unused first identifier"));
                }
                continue; // Array.from({ length }) supplies undefined for this unused value.
            }
            let ty = self.checker.get_type_at_location(name);
            if kind == ClosureKind::ViewAction && index == 0 {
                if name.kind() != Kind::Identifier || self.kind(ty) != ValueKind::Text {
                    return Err(self.error(name, "expected a string action parameter"));
                }
                let (_, var) = self.bind(name, Storage::Action)?;
                parameters.push(format!("{var}: &str"));
                continue;
            }
            if rest && self.kind(ty) != ValueKind::Array {
                return Err(self.error(param, "rest parameters require a T[] array"));
            }
            if self.kind(ty) == ValueKind::Frame {
                if !local
                    || is_async
                    || frame.is_some()
                    || name.kind() != Kind::Identifier
                    || default.is_some()
                    || rest
                    || parameter.question_token().is_some()
                    || node.body().is_none_or(|b| b.kind() != Kind::Block)
                {
                    return Err(self.error(
                        param,
                        "use one required Frame in a synchronous drawing helper with a block",
                    ));
                }
                let (_, var) = self.bind(name, Storage::Value)?;
                parameters.push(format!("{var}: &sdk::Screen<'_, H>"));
                frame = Some(var);
                continue;
            }
            let native = if self.kind(ty) == ValueKind::Screen {
                "sdk::Screen<'_, H>".to_owned()
            } else {
                self.rust_type(ty, name)?
            };
            if let Some(init) = default {
                let inner = self.optional_inner(ty).unwrap_or(ty);
                if self.maybe(ty).is_some_and(|shape| shape.undefined)
                    || !(self.kind(inner).scalar()
                        || matches!(self.kind(inner), ValueKind::Array | ValueKind::Record))
                {
                    return Err(self.error(
                        param,
                        "default parameters need scalar, record or array values without undefined",
                    ));
                }
                let value = self.expression_as(init, ty)?;
                parameters.push(format!("arg{index}: Option<{native}>"));
                self.declare_pattern(
                    name,
                    ty,
                    format!("match arg{index} {{ Some(v) => v, None => {value} }}"),
                    false,
                )?;
            } else if name.kind() == Kind::Identifier {
                let (_, name) = self.bind(name, Storage::Value)?;
                parameters.push(format!("{name}: {native}"));
            } else {
                parameters.push(format!("arg{index}: {native}"));
                self.declare_pattern(name, ty, format!("arg{index}"), false)?;
            }
        }
        let prologue = self.finish_body(prologue);
        let body = node
            .body()
            .ok_or_else(|| self.error(node, "requires a function body"))?;
        let result = self.rust_type(returned, node)?;
        let prefix = if is_async { "async " } else { "" };
        let start = format!(
            "{prefix}|{}| -> sdk::Result<{result}>",
            parameters.join(", ")
        );
        if body.kind() != Kind::Block {
            let value = self.expression_as(body, returned)?;
            return Ok(format!("{start} {{ {prologue} Ok({value}) }}"));
        }
        let at = self.body.len();
        self.line(format!("{start} {{"));
        if !prologue.is_empty() {
            self.line(prologue);
        }
        let outer = self.return_type.replace(returned);
        let was_catching = std::mem::take(&mut self.catching);
        let outer_needs_return_guard = std::mem::take(&mut self.needs_return_guard);
        let was_async = std::mem::replace(&mut self.asynchronous, is_async);
        if let Some(frame) = frame {
            self.check_drawing_scope(node)?;
            self.line(format!("let jsx_screen={frame};"));
            self.drawing = true;
        }
        self.block(body)?;
        self.drawing = false;
        self.catching = was_catching;
        self.asynchronous = was_async;
        self.return_type = outer;
        self.indent += 1;
        self.function_end(self.kind(returned));
        self.indent -= 1;
        self.needs_return_guard = outer_needs_return_guard;
        self.line("}");
        let output = self.finish_body(at);
        Ok(output.trim_start().to_owned())
    }

    fn variables(&mut self, list: Ast) -> Result<()> {
        if list.kind() != Kind::VariableDeclarationList
            || !list.flags().intersects(NodeFlags::Let | NodeFlags::Const)
            || list.flags().intersects(NodeFlags::Using)
        {
            return Err(self.error(list, "requires let or const declarations"));
        }
        for &declaration in list.as_variable_declaration_list().declarations().nodes() {
            let name = declaration.name().unwrap();
            let Some(init) = declaration.initializer() else {
                let ty = self.checker.get_type_at_location(name);
                if list.flags().contains(NodeFlags::Let)
                    && name.kind() == Kind::Identifier
                    && self.maybe(ty).is_some_and(|shape| shape.undefined)
                {
                    let native = self.rust_type(ty, name)?;
                    self.declare_local(name, format!("<{native}>::None"), true)?;
                    continue;
                }
                return Err(self.error(
                    declaration,
                    "locals require an initializer unless let explicitly admits undefined",
                ));
            };
            if self.reactive_local(declaration, init, list.flags().contains(NodeFlags::Const))? {
                continue;
            }
            if init.kind() == Kind::ArrowFunction {
                if !list.flags().contains(NodeFlags::Const) {
                    return Err(self.error(name, "function bindings must be const"));
                }
                let body = self.closure(init, ClosureKind::Ordinary, None)?;
                let (symbol, name) = self.bind(name, Storage::Value)?;
                self.functions.insert(symbol, init);
                self.line(format!("let {name} = {body};"));
                continue;
            }
            let mutable = list.flags().contains(NodeFlags::Let);
            if name.kind() != Kind::Identifier {
                let ty = if let Some(annotation) = declaration.type_node() {
                    self.checker.get_type_from_type_node_exported(annotation)
                } else {
                    self.checker.get_type_at_location(init)
                };
                let literal = unparenthesized(init);
                if name.kind() == Kind::ArrayBindingPattern
                    && literal.kind() == Kind::ArrayLiteralExpression
                    && tsrs_checker::is_tuple_type_exported(ty)
                {
                    self.literal_pattern(name, literal, mutable)?;
                } else {
                    let value = self.expression_as(init, ty)?;
                    self.declare_pattern(name, ty, value, mutable)?;
                }
                continue;
            }
            if !mutable && declaration.type_node().is_none() && self.integer_const(name, init)? {
                continue;
            }
            // Lower the initializer before introducing the binding.
            let target = self.checker.get_type_at_location(name);
            let literal = unparenthesized(init);
            let value = if declaration.type_node().is_none()
                && name.kind() == Kind::Identifier
                && literal.kind() == Kind::ArrayLiteralExpression
                && literal.elements().is_empty()
            {
                let scope = list
                    .parent()
                    .and_then(|p| p.parent())
                    .unwrap_or(self.file.as_node());
                self.evolving_array(name, scope)?
            } else {
                self.expression_as(init, target)?
            };
            self.declare_local(name, value, mutable)?;
        }
        Ok(())
    }

    fn block(&mut self, node: Ast) -> Result<()> {
        self.indent += 1;
        if node.kind() == Kind::Block {
            for &statement in node.statements() {
                self.statement(statement)?;
            }
        } else {
            self.statement(node)?;
        }
        self.indent -= 1;
        Ok(())
    }

    fn statement(&mut self, node: Ast) -> Result<()> {
        use Kind::*;
        match node.kind() {
            InterfaceDeclaration | TypeAliasDeclaration => {}
            VariableStatement => self.variables(node.as_variable_statement().declaration_list())?,
            FunctionDeclaration => {
                if self.drawing {
                    return Err(
                        self.error(node, "declare helper functions outside a drawing scope")
                    );
                }
                let name = node
                    .name()
                    .ok_or_else(|| self.error(node, "requires a local function name"))?;
                if node.as_function_declaration().asterisk_token().is_some() {
                    return Err(self.error(node, "generators are unsupported"));
                }
                if let Some((body, graphics)) = self.drawing_function(node)? {
                    let (symbol, name) = self.bind(name, Storage::Value)?;
                    self.graphics.insert(symbol, graphics);
                    self.line(format!("let {name} = {body};"));
                    return Ok(());
                }
                let body = self.closure(node, ClosureKind::Ordinary, None)?;
                let (symbol, name) = self.bind(name, Storage::Value)?;
                self.functions.insert(symbol, node);
                self.line(format!("let {name} = {body};"));
            }
            ExpressionStatement => {
                let expr = node.as_expression_statement().expression();
                let root = unparenthesized(expr);
                let value = if self.drawing
                    && matches!(
                        root.kind(),
                        JsxElement | JsxSelfClosingElement | JsxFragment
                    ) {
                    self.draw_statement(root)?
                } else if matches!(root.kind(), JsxElement | JsxSelfClosingElement) {
                    self.jsx_canvas(root)?
                } else {
                    self.expression(expr)?
                };
                self.line(format!("let _ = {value};"));
            }
            Block => {
                self.line("{");
                self.block(node)?;
                self.line("}");
            }
            ReturnStatement => {
                let value = node
                    .as_return_statement()
                    .expression()
                    .map(|expr| match self.return_type {
                        Some(target) => self.expression_as(expr, target),
                        None => self.expression(expr),
                    })
                    .transpose()?
                    .unwrap_or_else(|| {
                        if self
                            .return_type
                            .is_some_and(|ty| self.kind(ty) == ValueKind::Optional)
                        {
                            "None".into()
                        } else {
                            "()".into()
                        }
                    });
                self.emit_return(&value);
            }
            ThrowStatement => self.throw(node)?,
            ContinueStatement | BreakStatement if node.label().is_none() => self.jump(node)?,
            SwitchStatement => self.switch(node)?,
            IfStatement => {
                let expr = node.as_if_statement();
                let test = self.condition(expr.expression())?;
                self.line(format!("if {test} {{"));
                self.block(expr.then_statement())?;
                if let Some(other) = expr.else_statement() {
                    self.line("} else {");
                    self.block(other)?;
                }
                self.line("}");
            }
            WhileStatement => {
                let expr = node.as_while_statement();
                let test = self.condition(expr.expression())?;
                self.line(format!(
                    "#[allow(unused_labels)] 'ts{}: while {test} {{",
                    node.pos()
                ));
                self.block(expr.statement())?;
                self.line("}");
            }
            ForStatement => self.for_loop(node)?,
            ForOfStatement => self.for_of(node)?,
            TryStatement => self.try_statement(node)?,
            EmptyStatement => {}
            _ => return Err(self.error(node, format!("unsupported statement {:?}", node.kind()))),
        }
        Ok(())
    }

    fn awaited(&mut self, ty: P<Type>, node: Ast) -> Result<P<Type>> {
        self.checker
            .get_awaited_type_exported(ty)
            .ok_or_else(|| self.error(node, "cannot resolve Promise result"))
    }

    fn function_end(&mut self, kind: ValueKind) {
        if kind == ValueKind::Void {
            self.line("Ok(())");
        } else if kind == ValueKind::Optional {
            self.line("#[allow(unreachable_code)] { Ok(None) }");
        } else if self.needs_return_guard {
            // TS has already checked all return paths. Rust cannot infer that
            // all paths through a lowered try or switch return.
            self.line(
                "#[allow(unreachable_code)] { Err(String::from(\"missing function return\")) }",
            );
        }
    }

    fn emit_return(&mut self, value: &str) {
        if self.catching.is_some() {
            self.line(format!("return Ok(Some({value}));"));
        } else {
            self.line(format!("return Ok({value});"));
        }
    }
}

impl SdkCapability {
    fn value_kind(self, export: &str) -> Option<ValueKind> {
        Some(match (self, export) {
            (Self::Game, "Random") => ValueKind::Random,
            (Self::Surface, "Frame") => ValueKind::Frame,
            (Self::Surface, "Screen") => ValueKind::Screen,
            (Self::Numeric, "F32") => ValueKind::F32,
            (Self::Numeric, "U32") => ValueKind::U32,
            (Self::Numeric, "F32Buffer") => ValueKind::F32Buffer,
            (Self::View, "ViewNode") => ValueKind::ViewNode,
            (Self::View, "MountedView") => ValueKind::MountedView,
            _ => return None,
        })
    }

    fn imports(self) -> &'static [&'static str] {
        match self {
            Self::Runtime => &["nowMs", "print", "sleep", "parseJsonNumber"],
            Self::Surface => &[
                "open",
                "rgb",
                "Color",
                "Screen",
                "Frame",
                "Draw",
                "TextOptions",
                "Info",
            ],
            Self::Game => &["at", "setAt", "numberArg", "boolArg", "colorArg", "Random"],
            Self::Numeric => &[
                "f32",
                "u32",
                "f32Buffer",
                "numberArray",
                "F32",
                "U32",
                "F32Buffer",
            ],
            Self::Host => &[
                "emit",
                "request",
                "requestVoid",
                "nowMs",
                "sleep",
                "serviceResult",
                "ServiceStatus",
                "ServiceResult",
                "ServiceFailure",
            ],
            Self::Storage => &["exists", "readText", "writeText"],
            Self::Device => &[
                "Touch",
                "Motion",
                "supports",
                "readTouch",
                "readMotion",
                "Battery",
            ],
            Self::View => &[
                "label",
                "button",
                "mount",
                "unmount",
                "runPage",
                "computed",
                "signal",
                "reactive",
                "trackChanges",
                "Signal",
                "Computed",
                "render",
                "pollActions",
                "runView",
                "Bounds",
                "View",
                "ViewNode",
                "MountedView",
            ],
        }
    }
}

fn property(node: Ast) -> Option<&'static str> {
    let name = node
        .name()
        .filter(|name| name.kind() == Kind::Identifier)?
        .text();
    field_name(name).then_some(name)
}

fn field_name(name: &str) -> bool {
    let mut chars = name.bytes();
    chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == b'_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == b'_')
}

fn unparenthesized(mut node: Ast) -> Ast {
    while node.kind() == Kind::ParenthesizedExpression {
        node = node.as_parenthesized_expression().expression();
    }
    node
}

pub(crate) struct CheckedModule {
    pub lowered: Lowered,
    pub sdk: Option<serde_json::Value>,
    pub build_inputs: Vec<PathBuf>,
}

pub(crate) fn check(
    input: &Path,
    options: &BuildOptions,
    delivery: crate::profile::Delivery,
) -> Result<CheckedModule> {
    crate::with_workspace(
        input,
        options,
        delivery,
        move |workspace, input, temporary| {
            let mut build_inputs = workspace
                .rust_modules
                .values()
                .map(|module| module.directory.clone())
                .chain(workspace.package_inputs.iter().cloned())
                .collect();
            let sources =
                matches!(delivery, crate::profile::Delivery::Preview).then_some(&mut build_inputs);
            Ok(CheckedModule {
                lowered: crate::frontend::lower(workspace, input, temporary, sources)?,
                sdk: workspace.sdk.clone(),
                build_inputs,
            })
        },
    )
}
