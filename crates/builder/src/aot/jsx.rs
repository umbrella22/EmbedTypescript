//! Lower checked TSX directly. Layout exists only here; the target sees a flat
//! native view, or ordered draw calls in a frame owned by the application.
use super::reactive::Sources;
use super::{field_name, Ast, ClosureKind, Kind, Lower, ModifierFlags, SdkCapability, ValueKind};
use crate::Result;
use std::collections::{HashMap, HashSet};

// Only direct, infallible scalar reads can be evaluated eagerly as keys.
// Other pure expressions may still participate in damage tracking.
#[derive(Default)]
struct Inputs {
    keys: Vec<String>,
    expensive: bool,
    unknown: bool,
}

struct Element {
    node: Ast,
    name: Ast,
    props: Vec<(&'static str, Ast)>,
    children: Vec<Ast>,
}

impl Element {
    fn get(&self, name: &str) -> Option<Ast> {
        self.props.iter().find(|p| p.0 == name).map(|p| p.1)
    }
    fn require(&self, lower: &Lower, name: &str) -> Result<Ast> {
        self.get(name).ok_or_else(|| {
            lower.error(self.node, format!("<{}> requires {name}", self.name.text()))
        })
    }
    fn allow(&self, lower: &Lower, allowed: &[&str]) -> Result<()> {
        for &(name, value) in &self.props {
            if !allowed.contains(&name) {
                return Err(lower.error(
                    value,
                    format!("unexpected {name} on <{}>", self.name.text()),
                ));
            }
        }
        Ok(())
    }
    fn number(&self, lower: &Lower, name: &str, default: Option<i32>) -> Result<i32> {
        if let (None, Some(v)) = (self.get(name), default) {
            return Ok(v);
        }
        let n = self.require(lower, name)?;
        if n.kind() == Kind::NumericLiteral {
            if let Ok(value) = n.text().parse::<u16>() {
                return Ok(value.into());
            }
        }
        Err(lower.error(
            n,
            format!("layout {name} must be a nonnegative integer literal <= 65535"),
        ))
    }
}

const BOX: [&str; 4] = ["x", "y", "width", "height"];
type Bounds = [i32; 4];

enum Widget {
    Node(String, Option<Sources>),
    Component(String, Ast),
}

pub(super) struct Graphics {
    expanded: Option<usize>,
    decl: Ast,
    tiles: Option<Tiles>,
}

// Only the compiler holds this alternative. The chosen path either evaluates
// a flat tile list or calls the ordinary drawing closures, never both.
#[derive(Default)]
struct Tiles {
    mixed: bool,
    setup: String,
    count: usize,
}

impl Tiles {
    const LIMIT: usize = 32;

    fn names(range: std::ops::Range<usize>) -> String {
        range
            .map(|i| format!("tile{i}"))
            .collect::<Vec<_>>()
            .join(",")
    }

    fn array(&self) -> String {
        format!("{{ {} [{}] }}", self.setup, Self::names(0..self.count))
    }

    // Keep argument evaluation and local bindings inside each call's scope.
    // The generated names cannot shadow TS locals (unique vN_* names).
    fn append(&mut self, group: &Tiles, props: &str) -> bool {
        let end = self.count + group.count;
        if end > Self::LIMIT {
            return false;
        }
        let args = if props.is_empty() {
            String::new()
        } else {
            format!("let props = {props};")
        };
        self.setup.push_str(&format!(
            "let [{}] = {{ {args} {} }};",
            Self::names(self.count..end),
            group.array()
        ));
        self.mixed |= group.mixed;
        self.count = end;
        true
    }

    fn push(&mut self, tile: &str) {
        self.setup
            .push_str(&format!("let tile{} = {tile};", self.count));
        self.count += 1;
    }
}

#[derive(Default)]
struct Tree {
    expanded: usize,
    dynamic: bool,
    widgets: Vec<Widget>,
    forwarded: HashMap<Ast, Ast>,
    keys: HashSet<String>,
    paint: Vec<String>,
    tiles: Option<Tiles>,
    taps: Vec<String>,
    canvas: bool,
    interactive: bool,
    clicks: Option<Vec<String>>,
    page: bool,
    theme: super::theme::Theme,
    setup: String,
}

impl Lower<'_> {
    fn element(&self, node: Ast) -> Result<Element> {
        let (name, attrs, children) = match node.kind() {
            Kind::JsxElement => {
                let e = node.as_jsx_element();
                let o = e.opening_element().as_jsx_opening_element();
                (o.tag_name(), o.attributes(), e.children().nodes())
            }
            Kind::JsxSelfClosingElement => {
                let e = node.as_jsx_self_closing_element();
                (e.tag_name(), e.attributes(), &[][..])
            }
            _ => return Err(self.error(node, "expected a TSX element; use text={...} for content")),
        };
        if name.kind() != Kind::Identifier {
            return Err(self.error(name, "expected a simple TSX tag"));
        }
        let mut props = Vec::new();
        for &item in attrs.as_jsx_attributes().properties().nodes() {
            if item.kind() != Kind::JsxAttribute {
                return Err(self.error(item, "TSX spread attributes are unsupported"));
            }
            let a = item.as_jsx_attribute();
            if a.name().kind() != Kind::Identifier || !field_name(a.name().text()) {
                return Err(self.error(item, "expected a named TSX attribute"));
            }
            let key = a.name().text();
            if props.iter().any(|&(k, _)| k == key) {
                return Err(self.error(item, "duplicate TSX attribute"));
            }
            let value = a
                .initializer()
                .and_then(|v| match v.kind() {
                    Kind::StringLiteral => Some(v),
                    Kind::JsxExpression => v.as_jsx_expression().expression(),
                    _ => None,
                })
                .ok_or_else(|| self.error(item, "TSX attributes require explicit values"))?;
            props.push((key, value));
        }
        let children = children
            .iter()
            .copied()
            .filter(|c| match c.kind() {
                Kind::JsxText => !c.as_jsx_text().text().trim().is_empty(),
                Kind::JsxExpression => c.as_jsx_expression().expression().is_some(),
                _ => true,
            })
            .collect();
        Ok(Element {
            node,
            name,
            props,
            children,
        })
    }

    pub(super) fn jsx_view(&mut self, node: Ast) -> Result<String> {
        self.view_body(node, &mut Tree::default())
    }

    pub(super) fn page(&mut self, node: Ast, args: &[Ast]) -> Result<String> {
        let [view, action, wake] = *args else {
            return Err(self.error(node, "runPage requires view, action and wake callbacks"));
        };
        let with_value = action.kind() == Kind::ArrowFunction && action.parameters().len() == 2;
        for (cb, arity, asynchronous) in [
            (view, 0, false),
            (action, if with_value { 2 } else { 1 }, false),
            (wake, 0, true),
        ] {
            if cb.kind() != Kind::ArrowFunction
                || cb.parameters().len() != arity
                || cb.modifier_flags().intersects(ModifierFlags::Async) != asynchronous
            {
                return Err(self.error(
                    cb,
                    "runPage expects () => view, (action) => void, async () => boolean",
                ));
            }
        }
        let result = self.function_result(action);
        if self.kind(result) != ValueKind::Void {
            return Err(self.error(action, "page action must return void"));
        }
        let body = super::unparenthesized(view.body().unwrap());
        let mut tree = Tree {
            page: true,
            ..Default::default()
        };
        let view = if matches!(body.kind(), Kind::JsxElement | Kind::JsxSelfClosingElement)
            && self.element(body)?.name.text() == "view"
        {
            self.view_body(body, &mut tree)?
        } else {
            let view = self.closure(view, ClosureKind::Ordinary, None)?;
            format!("|_| ({view})().map(sdk::view::Frame::Full)")
        };
        let action = self.closure(action, ClosureKind::ViewAction, None)?;
        let action = if with_value {
            action
        } else {
            format!("|a,_| ({action})(a)")
        };
        let wake = self.closure(wake, ClosureKind::Ordinary, None)?;
        Ok(format!(
            "{{ {} sdk::view::run_page_borrowed(sdk, {view}, {action}, {wake}).await? }}",
            tree.setup
        ))
    }

    // Inline events are compiled beside their render function, not stored in
    // nodes. A direct expression body guarantees both have identical captures.
    pub(super) fn inline_view(&mut self, view: Ast) -> Result<String> {
        if view.kind() != Kind::ArrowFunction
            || !view.parameters().is_empty()
            || view.modifier_flags().intersects(ModifierFlags::Async)
        {
            return Err(self.error(view, "expected runView(() => <view>...</view>)"));
        }
        let node = super::unparenthesized(view.body().unwrap());
        let mut tree = Tree {
            clicks: Some(Vec::new()),
            ..Default::default()
        };
        let render = self.view_body(node, &mut tree)?;
        let handlers = tree.clicks.unwrap();
        if handlers.is_empty() {
            return Err(self.error(
                node,
                "inline runView needs an onClick callback; for components pass an action handler",
            ));
        }
        Ok(format!("sdk::view::run_borrowed(sdk, || Ok({render}), |action| match action {{ {} _ => Err(String::from(\"unknown view action\")) }}).await?", handlers.join("")))
    }

    fn handler(&mut self, cb: Ast) -> Result<String> {
        if cb.kind() != Kind::ArrowFunction
            || !cb.parameters().is_empty()
            || cb.modifier_flags().intersects(ModifierFlags::Async)
        {
            return Err(self.error(cb, "expected a synchronous () => void arrow handler"));
        }
        let result = self.function_result(cb);
        if self.kind(result) != ValueKind::Void {
            return Err(self.error(cb, "event handler must return void; use a block body"));
        }
        self.closure(cb, ClosureKind::Ordinary, None)
    }

    fn view_body(&mut self, node: Ast, tree: &mut Tree) -> Result<String> {
        let root = self.element(node)?;
        if !self
            .workspace
            .sdk_capabilities
            .contains_key(&SdkCapability::View)
        {
            return Err(self.error(node, "TSX views require the SDK view capability"));
        }
        if root.name.text().starts_with(char::is_uppercase) {
            return self.component(&root);
        }
        if root.name.text() != "view" {
            return Err(self.error(
                node,
                "expected <view> or a function component; <canvas> must be a standalone statement",
            ));
        }
        root.allow(self, &["onMount", "onUnmount", "theme"])?;
        if let Some(theme) = root.get("theme") {
            tree.theme = self.theme(theme)?;
        }
        for &child in &root.children {
            self.widget(child, None, tree)?;
        }
        if tree.widgets.is_empty() {
            return Err(self.error(node, "empty view"));
        }
        if tree.widgets.len() > embedts_device::view_wire::WIDGETS_MAX {
            return Err(self.error(node, "native views support at most 32 widgets"));
        }
        if tree.widgets.len() > embedts_device::view_wire::BASE_WIDGETS {
            self.services.standard.insert("view.widgets32".into());
        }
        let mut hooks = String::new();
        if root.get("onMount").is_some() || root.get("onUnmount").is_some() {
            let hook = |name| match root.get(name) {
                None => Ok(String::from("None")),
                Some(n) if n.kind() == Kind::StringLiteral && !n.text().is_empty() => {
                    Ok(format!("Some({:?})", n.text()))
                }
                Some(n) => Err(self.error(n, "lifecycle actions must be nonempty string literals")),
            };
            hooks = format!(
                "sdk::view::scope(&mut nodes,{}, {})?; ",
                hook("onMount")?,
                hook("onUnmount")?
            );
        }
        if tree.page && self.flatten_page(tree) {
            return Ok(self.page_renderer(tree, &hooks));
        }
        // Preserve the single allocation for a static list; consume unique
        // component output rather than cloning labels into the parent tree.
        let mut out = format!(
            "{{ let mut nodes=alloc::vec::Vec::with_capacity({}); ",
            tree.widgets.len()
        );
        for child in tree.widgets.drain(..) {
            match child {
                Widget::Node(value, _) => out.push_str(&format!("nodes.push({value}); ")),
                Widget::Component(value, _) => {
                    out.push_str(&format!("nodes.extend(({value}).into_vec()); "))
                }
            }
        }
        out.push_str(&hooks);
        out.push_str("sdk::Array::from_vec(nodes) }");
        if tree.page {
            Ok(format!("|_| Ok(sdk::view::Frame::Full({out}))"))
        } else {
            Ok(out)
        }
    }

    // Keep the ordinary checked component calls intact unless every component
    // can be mapped to fixed page slots. Preserve the original service checks
    // and runtime validation of duplicate keys across component boundaries.
    fn flatten_page(&mut self, tree: &mut Tree) -> bool {
        if tree.widgets.iter().all(|w| matches!(w, Widget::Node(..))) {
            return true;
        }
        let mut slots = Vec::new();
        for widget in &tree.widgets {
            match widget {
                Widget::Node(value, deps) => slots.push(Widget::Node(value.clone(), deps.clone())),
                Widget::Component(_, node) => {
                    let Some(children) = self.component_slots(*node) else {
                        return false;
                    };
                    slots.extend(children);
                }
            }
            if slots.len() > embedts_device::view_wire::WIDGETS_MAX {
                return false;
            }
        }
        tree.widgets = slots;
        true
    }

    // A single return, no lifecycle or nested calls, and one direct use per
    // scalar prop. Never substitute source text or rebind a caller identifier.
    fn component_slots(&mut self, node: Ast) -> Option<Vec<Widget>> {
        let call = self.element(node).ok()?;
        let id = self.symbol(call.name).ok()?;
        let decl = self.functions[&id];
        let body = decl.body()?;
        let &[ret] = body.statements() else {
            return None;
        };
        if ret.kind() != Kind::ReturnStatement {
            return None;
        }
        let root = self
            .element(super::unparenthesized(
                ret.as_return_statement().expression()?,
            ))
            .ok()?;
        if root.name.text() != "view" || root.props.iter().any(|(k, _)| *k != "theme") {
            return None;
        }
        let param = match decl.parameters() {
            [] => None,
            [p] => Some(self.symbol(p.name()?).ok()?),
            _ => return None,
        };
        // Start from the component's own theme, never the caller's layout.
        let mut local = Tree {
            page: true,
            ..Default::default()
        };
        if let Some(theme) = root.get("theme") {
            local.theme = self.theme(theme).ok()?;
        }
        let mut args: HashMap<_, _> = call.props.into_iter().collect();
        let mut pending = root.children.clone();
        while let Some(child) = pending.pop() {
            let e = self.element(child).ok()?;
            match e.name.text() {
                "grid" | "column" | "row" => pending.extend(e.children),
                "label" | "button" | "progress" | "slider" | "switch" | "icon" => (),
                _ => return None,
            }
            for (name, expr) in e.props {
                use Kind::*;
                let read = super::unparenthesized(expr);
                match read.kind() {
                    StringLiteral
                    | NoSubstitutionTemplateLiteral
                    | NumericLiteral
                    | TrueKeyword
                    | FalseKeyword => continue,
                    PropertyAccessExpression => (),
                    _ => return None,
                }
                let field = read.as_property_access_expression();
                let base = super::unparenthesized(field.expression());
                if base.kind() != Identifier || self.symbol(base).ok()? != param? {
                    return None;
                }
                let arg = args.remove(field.name().text())?;
                let kind = match name {
                    "text" => ValueKind::Text,
                    "value" => ValueKind::Number,
                    "checked" => ValueKind::Bool,
                    _ => return None,
                };
                if self.kind_at(read) != kind || self.kind_at(arg) != kind {
                    return None;
                }
                self.dependencies(arg, &mut Sources::default())?;
                local.forwarded.insert(expr, arg);
            }
        }
        if !args.is_empty() {
            return None;
        }
        for child in root.children {
            self.widget(child, None, &mut local).ok()?;
        }
        (!local.widgets.is_empty()).then_some(local.widgets)
    }

    fn page_renderer(&mut self, tree: &mut Tree, hooks: &str) -> String {
        let n = tree.widgets.len();
        // Build one bitset for each exact dependency key in first-use order.
        // An untracked node may write a signal; never share across that point.
        let mut first = HashMap::new();
        let mut groups = vec![None; n];
        let mut untracked = 0u32;
        for (i, widget) in tree.widgets.iter().enumerate() {
            let Widget::Node(_, Some(sources)) = widget else {
                untracked |= 1u32 << i;
                first.clear();
                continue;
            };
            if sources.is_empty() {
                continue;
            }
            let group = first
                .entry(sources.guard(&mut self.observed))
                .or_insert_with_key(|key| {
                    // The initial u32::MAX mount forces even zero-version slots.
                    tree.setup
                        .push_str(&format!("let mut seen_{i}=[0u64;{}]; ", key.len()));
                    groups[i] = Some((key.join(","), 0u32));
                    i
                });
            groups[*group].as_mut().unwrap().1 |= 1u32 << i;
        }
        let valid = u32::MAX >> (32 - n);
        let mut body = String::from("|changed:u32| { let mut mask=changed");
        if valid != u32::MAX {
            body.push_str(&format!(" & {valid}u32"));
        }
        body.push_str("; ");
        if untracked != 0 {
            body.push_str(&format!("mask |= {untracked}u32; "));
        }
        let emit = |body: &mut String, i: usize| {
            if let Some((versions, bits)) = &groups[i] {
                body.push_str(&format!(
                    "let v=[{versions}]; if seen_{i}!=v {{ seen_{i}=v; mask |= {bits}u32; }}\n"
                ));
            }
        };
        if untracked == 0 {
            // Nothing can change during evaluation. Resolve the entire mask
            // before constructing any nodes, including the all-clean case.
            for i in 0..n {
                emit(&mut body, i);
            }
            body.push_str("if mask==0 { return Ok(sdk::view::Frame::Patch(0,alloc::vec::Vec::new())); }\nlet mut edits=alloc::vec::Vec::with_capacity(mask.count_ones() as usize); ");
        } else {
            body.push_str(&format!("let mut edits=alloc::vec::Vec::with_capacity(if changed==u32::MAX {{ {n} }} else {{ 0 }}); "));
        }
        for (i, widget) in tree.widgets.drain(..).enumerate() {
            let Widget::Node(value, deps) = widget else {
                unreachable!()
            };
            if untracked != 0 {
                emit(&mut body, i);
            }
            if deps.is_some() {
                body.push_str(&format!("if mask & (1u32 << {i}) != 0 {{ "));
            }
            if i == 0 && !hooks.is_empty() {
                body.push_str(&format!(
                    "let mut nodes=[{value}]; {hooks} let [first]=nodes; edits.push(first); "
                ));
            } else {
                body.push_str(&format!("edits.push({value}); "));
            }
            if deps.is_some() {
                body.push_str("}\n");
            }
        }
        // Put the mutable locals in the enclosing async block. The closure
        // borrows app locals as well, so it cannot be a move closure.
        body + "Ok(sdk::view::Frame::Patch(mask,edits)) }"
    }

    // A function component is an ordinary checked function with a value-record
    // parameter. Resolve its symbol (including imported aliases), never its spelling.
    fn component(&mut self, root: &Element) -> Result<String> {
        let symbol = self.symbol(root.name)?;
        let &decl = self
            .functions
            .get(&symbol)
            .ok_or_else(|| self.error(root.name, "expected a declared function component"))?;
        if !root.children.is_empty() || decl.modifier_flags().intersects(ModifierFlags::Async) {
            return Err(self.error(root.node, "components must be synchronous and self-closing"));
        }
        let result = self.function_result(decl);
        if self.kind(result) != ValueKind::Array || {
            let item = self.array_item(result, root.node)?;
            self.kind(item) != ValueKind::ViewNode
        } {
            return Err(self.error(root.name, "component must return a native view"));
        }
        let props = self.component_props(root, decl)?;
        Ok(format!("{}({props})?", self.bindings[&symbol].name))
    }

    fn component_props(&mut self, root: &Element, decl: Ast) -> Result<String> {
        let props = match decl.parameters() {
            [] if root.props.is_empty() => String::new(),
            [param] => {
                if param.as_parameter_declaration().initializer().is_some() {
                    return Err(self.error(
                        *param,
                        "default individual component props, not the props record",
                    ));
                }
                let ty = self.checker.get_type_at_location(param.name().unwrap());
                if self.kind(ty) != ValueKind::Record {
                    return Err(self.error(root.name, "component props must be a record"));
                }
                let id = self.record(ty, root.node)?;
                let mut fields = Vec::new();
                for &(name, expr) in &root.props {
                    let target = self.field_type(ty, name, expr)?;
                    let value = if expr.kind() == Kind::StringLiteral {
                        let text = format!("String::from({:?})", expr.text());
                        if let Some(shape) = self.maybe(target) {
                            shape.wrap(text)
                        } else {
                            text
                        }
                    } else {
                        self.expression_as(expr, target)?
                    };
                    fields.push(format!("f_{name}: {value}"));
                }
                for (name, _) in &self.records[id].fields {
                    let present = root.props.iter().any(|(k, _)| *k == name);
                    if self.records[id].presence.contains(name) {
                        fields.push(format!("has_{name}: {present}"));
                    }
                    if !present {
                        if !self
                            .checker
                            .get_property_of_type_exported(ty, name)
                            .is_some_and(|s| s.flags().contains(tsrs_ast::SymbolFlags::Optional))
                        {
                            return Err(
                                self.error(root.name, "expected all required component props")
                            );
                        }
                        fields.push(format!("f_{name}: None"));
                    }
                }
                format!("Record{id} {{ {} }}", fields.join(","))
            }
            _ => return Err(self.error(root.node, "component requires zero or one props record")),
        };
        Ok(props)
    }

    // Follow synchronous helpers too. A captured lease cannot be used
    // to close the screen or open a second frame during this paint.
    pub(super) fn check_drawing_scope(&mut self, body: Ast) -> Result<()> {
        let mut pending = vec![body];
        let mut visited = HashSet::new();
        while let Some(node) = pending.pop() {
            if node.kind() == Kind::AwaitExpression {
                return Err(self.error(node, "drawing must be synchronous"));
            }
            // A legacy fragment may also be reached through a Draw tag.
            if node.kind() == Kind::JsxSelfClosingElement {
                let name = node.as_jsx_self_closing_element().tag_name();
                if name.kind() == Kind::Identifier && name.text().starts_with(char::is_uppercase) {
                    let sym = self.symbol(name)?;
                    if let Some(component) = self.graphics.get(&sym) {
                        if visited.insert(component.decl) {
                            pending.push(component.decl);
                        }
                    }
                }
            }
            if node.kind() == Kind::CallExpression {
                let call = super::unparenthesized(node.as_call_expression().expression());
                if call.kind() == Kind::PropertyAccessExpression
                    && self.kind_at(call.as_property_access_expression().expression())
                        == ValueKind::Screen
                {
                    return Err(
                        self.error(call, "use the borrowed Frame, not a Screen, while drawing")
                    );
                }
                if call.kind() == Kind::Identifier {
                    let sym = self.symbol(call)?;
                    if self.imports.get(&sym) == Some(&"open") {
                        return Err(self.error(call, "cannot open a screen while drawing"));
                    }
                    if let Some(&decl) = self.functions.get(&sym) {
                        if visited.insert(decl) {
                            pending.push(decl);
                        }
                    }
                }
            }
            node.for_each_child(&mut |child| {
                pending.push(child);
                false
            });
        }
        Ok(())
    }

    fn drawing_body(&mut self, decl: Ast, body: Ast) -> Result<String> {
        let at = self.body.len();
        let result = self.function_result(decl);
        let outer = self.return_type.replace(result);
        let catching = self.catching.take();
        let guard = std::mem::take(&mut self.needs_return_guard);
        let async_outer = std::mem::take(&mut self.asynchronous);
        self.drawing = true;
        self.block(body)?;
        self.drawing = false;
        self.return_type = outer;
        self.catching = catching;
        self.needs_return_guard = guard;
        self.asynchronous = async_outer;
        Ok(self.finish_body(at))
    }

    fn paint_node(&mut self, node: Ast, tree: &mut Tree) -> Result<()> {
        if node.kind() != Kind::JsxFragment {
            return self.widget(node, None, tree);
        }
        for &child in node.as_jsx_fragment().children().nodes() {
            match child.kind() {
                Kind::JsxText if child.as_jsx_text().text().trim().is_empty() => continue,
                Kind::JsxExpression if child.as_jsx_expression().expression().is_none() => continue,
                _ => self.paint_node(child, tree)?,
            }
        }
        Ok(())
    }

    pub(super) fn draw_statement(&mut self, node: Ast) -> Result<String> {
        let mut tree = Tree {
            canvas: true,
            ..Default::default()
        };
        self.paint_node(node, &mut tree)?;
        Ok(format!("{{ {} }}", tree.paint.join("\n")))
    }

    // Only straight-line drawing can be flattened into a fixed array.
    fn paints(statements: &[Ast]) -> Option<Vec<Ast>> {
        statements
            .iter()
            .map(|stmt| {
                if stmt.kind() != Kind::ExpressionStatement {
                    return None;
                }
                let n = super::unparenthesized(stmt.as_expression_statement().expression());
                matches!(
                    n.kind(),
                    Kind::JsxElement | Kind::JsxSelfClosingElement | Kind::JsxFragment
                )
                .then_some(n)
            })
            .collect()
    }

    pub(super) fn frame_call(&mut self, node: Ast, target: &str, args: &[Ast]) -> Result<String> {
        let &[clear, cb] = args else {
            return Err(self.error(node, "frame requires a clear color and a synchronous arrow"));
        };
        let cb = super::unparenthesized(cb);
        if cb.kind() != Kind::ArrowFunction
            || cb.modifier_flags().intersects(ModifierFlags::Async)
            || !cb.type_parameters().is_empty()
            || cb.body().is_none_or(|b| b.kind() != Kind::Block)
        {
            return Err(self.error(
                cb,
                "frame requires an inline synchronous arrow with a block",
            ));
        }
        let clear = self.color(clear, false)?;
        let body = cb.body().unwrap();
        self.check_drawing_scope(body)?;
        let bind = match cb.parameters() {
            [] => String::new(),
            [p] => {
                let param = p.as_parameter_declaration();
                let n = param.name();
                if n.kind() != Kind::Identifier
                    || self.kind_at(n) != ValueKind::Frame
                    || param.initializer().is_some()
                    || param.question_token().is_some()
                    || param.dot_dot_dot_token().is_some()
                {
                    return Err(self.error(n, "use one direct Frame parameter"));
                }
                let (_, var) = self.bind(n, super::Storage::Value)?;
                format!("let {var}=jsx_screen;")
            }
            _ => return Err(self.error(cb, "expected at most one Frame parameter")),
        };
        let mut tree = Tree {
            canvas: true,
            ..Default::default()
        };
        if let Some(paints) = Self::paints(body.statements()) {
            tree.tiles = Some(Tiles::default());
            for child in paints {
                self.paint_node(child, &mut tree)?;
            }
        } else {
            tree.dynamic = true;
            let code = self.drawing_body(cb, body)?;
            tree.paint.push(format!("{bind} {code}"));
        }
        Ok(self.submit_frame(target, &clear, tree, true, true))
    }

    // A fragment has no standalone runtime value. Pass the borrowed screen
    // to a synchronous drawing closure. Keep its symbols separate from View
    // functions so the two calling conventions can never be interchanged.
    pub(super) fn drawing_function(&mut self, decl: Ast) -> Result<Option<(String, Graphics)>> {
        let Some(body) = decl.body() else {
            return Ok(None);
        };
        let marked = decl
            .type_node()
            .filter(|ty| ty.kind() == Kind::TypeReference)
            .map(|ty| ty.as_type_reference_node().type_name())
            .filter(|n| n.kind() == Kind::Identifier)
            .and_then(|name| self.symbol(name).ok())
            .is_some_and(|sym| self.imports.get(&sym) == Some(&"Draw"));
        let statements = body.statements();
        let (locals, paints) = if marked {
            self.check_drawing_scope(decl)?;
            let n = statements
                .iter()
                .take_while(|s| s.kind() == Kind::VariableStatement)
                .count();
            (&statements[..n], Self::paints(&statements[n..]))
        } else {
            let Some((&last, locals)) = statements.split_last() else {
                return Ok(None);
            };
            if last.kind() != Kind::ReturnStatement {
                return Ok(None);
            }
            let Some(value) = last
                .as_return_statement()
                .expression()
                .map(super::unparenthesized)
            else {
                return Ok(None);
            };
            if value.kind() != Kind::JsxFragment {
                return Ok(None);
            }
            (locals, Some(vec![value]))
        };
        if decl.modifier_flags().intersects(ModifierFlags::Async)
            || !decl.type_parameters().is_empty()
        {
            return Err(self.error(
                decl,
                "graphics components must be synchronous and non-generic",
            ));
        }
        let mut eligible = true;
        let mut parameters = String::from("jsx_screen: &sdk::Screen<'_, H>");
        let at = self.body.len();
        match decl.parameters() {
            [] => (),
            [param] => {
                let param = param.as_parameter_declaration();
                let name = param.name();
                let ty = self.checker.get_type_at_location(name);
                if self.kind(ty) != ValueKind::Record
                    || param.initializer().is_some()
                    || param.question_token().is_some()
                    || param.dot_dot_dot_token().is_some()
                {
                    return Err(self.error(name, "graphics component expects a props record"));
                }
                let id = self.record(ty, name)?;
                if name.kind() == Kind::ObjectBindingPattern {
                    eligible = name
                        .as_binding_pattern()
                        .elements()
                        .nodes()
                        .iter()
                        .all(|v| v.as_binding_element().initializer().is_none());
                }
                parameters.push_str(&format!(", props: Record{id}"));
                self.declare_pattern(name, ty, "props".into(), false)?;
            }
            _ => return Err(self.error(decl, "graphics component accepts one props record")),
        }
        let Some(paints) = paints else {
            fn contains_drawing(node: Ast) -> bool {
                matches!(node.kind(), Kind::JsxElement | Kind::JsxSelfClosingElement)
                    || node.for_each_child(&mut contains_drawing)
            }
            if !contains_drawing(body) {
                return Err(self.error(decl, "a Draw function must contain a drawing tag"));
            }
            let setup = self.finish_body(at);
            let code = self.drawing_body(decl, body)?;
            return Ok(Some((
                format!("|{parameters}| -> sdk::Result<()> {{ {setup} {code} Ok(()) }}"),
                Graphics {
                    decl,
                    tiles: None,
                    expanded: None,
                },
            )));
        };
        let was_async = std::mem::take(&mut self.asynchronous);
        let mut caches = Vec::new();
        for &local in locals {
            if local.kind() != Kind::VariableStatement {
                return Err(self.error(
                    local,
                    "only local declarations may precede a graphics fragment",
                ));
            }
            let list = local.as_variable_statement().declaration_list();
            if let Some(cache) = self.graphics_constant(list)? {
                caches.push(cache);
                continue;
            }
            self.statement(local)?;
            eligible &= list.flags().contains(super::NodeFlags::Const)
                && list
                    .as_variable_declaration_list()
                    .declarations()
                    .nodes()
                    .iter()
                    .all(|decl| {
                        decl.name().is_some_and(|n| n.kind() == Kind::Identifier)
                            && decl.initializer().is_some_and(|v| self.tile_value(v))
                    });
        }
        let mut tree = Tree {
            tiles: eligible.then(Tiles::default),
            canvas: true,
            ..Default::default()
        };
        for child in paints {
            self.paint_node(child, &mut tree)?;
        }
        self.asynchronous = was_async;
        if tree.paint.is_empty() {
            return Err(self.error(decl, "empty graphics fragment"));
        }
        let setup = self.finish_body(at);
        for cache in caches {
            self.line(format!("let {cache} = sdk::reactive::Last::empty();"));
        }
        let draws = tree.paint.join("\n");
        if let Some(tiles) = &mut tree.tiles {
            tiles.setup.insert_str(0, &setup);
        }
        Ok(Some((
            format!("|{parameters}| -> sdk::Result<()> {{ {setup} {draws} Ok(()) }}"),
            Graphics {
                expanded: (!tree.dynamic).then_some(tree.expanded),
                decl,
                tiles: tree.tiles,
            },
        )))
    }

    // Cache costly local expressions only. Never memoize the function's
    // draw calls, which still need to run after a clear or an overlap.
    fn graphics_constant(&mut self, list: Ast) -> Result<Option<String>> {
        let &[decl] = list.as_variable_declaration_list().declarations().nodes() else {
            return Ok(None);
        };
        let (Some(name), Some(init)) = (decl.name(), decl.initializer()) else {
            return Ok(None);
        };
        if !list.flags().contains(super::NodeFlags::Const)
            || name.kind() != Kind::Identifier
            || decl.type_node().is_some()
            || !matches!(self.kind_at(init), ValueKind::Number | ValueKind::Text)
        {
            return Ok(None);
        }
        let mut inputs = Inputs::default();
        if !self.graphics_value(init, &mut inputs)
            || inputs.unknown
            || !inputs.expensive
            || !(1..=4).contains(&inputs.keys.len())
        {
            return Ok(None);
        }
        let cache = format!("last_{}", self.next_name);
        let target = self.checker.get_type_at_location(name);
        let value = self.expression_as(init, target)?;
        let key = inputs.keys.join(",");
        let read = if self.kind(target) == ValueKind::Text {
            "read_repeated"
        } else {
            "read"
        };
        self.declare_local(
            name,
            format!("{cache}.{read}([{key}], || Ok({value}))?"),
            false,
        )?;
        Ok(Some(cache))
    }

    fn tile_value(&mut self, node: Ast) -> bool {
        self.graphics_value(
            node,
            &mut Inputs {
                unknown: true,
                ..Default::default()
            },
        )
    }

    fn graphics_value(&mut self, node: Ast, inputs: &mut Inputs) -> bool {
        use Kind::*;
        let node = super::unparenthesized(node);
        match node.kind() {
            NumericLiteral
            | TrueKeyword
            | FalseKeyword
            | StringLiteral
            | NoSubstitutionTemplateLiteral => true,
            Identifier | PropertyAccessExpression => {
                let kind = self.kind_at(node);
                if !kind.scalar() {
                    return false;
                }
                let local = if node.kind() == Identifier {
                    self.immutable_local(node)
                } else {
                    let member = node.as_property_access_expression();
                    let base = super::unparenthesized(member.expression());
                    if member.question_dot_token().is_some()
                        || base.kind() != Identifier
                        || self.kind_at(base) != ValueKind::Record
                    {
                        return false;
                    }
                    let name = member.name().text();
                    self.immutable_local(base).and_then(|var| {
                        let ty = self.checker.get_type_at_location(base);
                        let field = self.field_type(ty, name, node).ok()?;
                        (field_name(name) && self.kind(field) == kind)
                            .then(|| format!("{var}.f_{name}"))
                    })
                };
                if !inputs.unknown {
                    let key = match (local, kind) {
                        (Some(v), ValueKind::Number) => format!("sdk::reactive::number_key({v})"),
                        (Some(v), ValueKind::Bool) => format!("u64::from({v})"),
                        _ => {
                            inputs.unknown = true;
                            return true;
                        }
                    };
                    if !inputs.keys.contains(&key) {
                        inputs.keys.push(key);
                    }
                }
                true
            }
            BinaryExpression => {
                let e = node.as_binary_expression();
                matches!(
                    e.operator_token().kind(),
                    PlusToken
                        | MinusToken
                        | AsteriskToken
                        | SlashToken
                        | PercentToken
                        | LessThanToken
                        | GreaterThanToken
                        | LessThanEqualsToken
                        | GreaterThanEqualsToken
                        | EqualsEqualsEqualsToken
                        | ExclamationEqualsEqualsToken
                        | BarBarToken
                        | AmpersandAmpersandToken
                ) && self.graphics_value(e.left(), inputs)
                    && self.graphics_value(e.right(), inputs)
            }
            ConditionalExpression => {
                let e = node.as_conditional_expression();
                self.graphics_value(e.condition(), inputs)
                    && self.graphics_value(e.when_true(), inputs)
                    && self.graphics_value(e.when_false(), inputs)
            }
            PrefixUnaryExpression => {
                let expr = node.as_prefix_unary_expression();
                matches!(expr.operator(), ExclamationToken | MinusToken | PlusToken)
                    && self.graphics_value(expr.operand(), inputs)
            }
            TemplateExpression => {
                inputs.expensive = true;
                node.as_template_expression()
                    .template_spans()
                    .nodes()
                    .iter()
                    .all(|part| self.graphics_value(part.as_template_span().expression(), inputs))
            }
            CallExpression
                if node.as_call_expression().expression().kind() == PropertyAccessExpression =>
            {
                let call = node.as_call_expression();
                let member = call.expression().as_property_access_expression();
                let name = member.name().text();
                let arity = super::calls::math_arity(name);
                if arity != 0
                    && arity == call.arguments().nodes().len()
                    && call.question_dot_token().is_none()
                    && member.question_dot_token().is_none()
                    && self.global(member.expression(), "Math")
                {
                    inputs.expensive |= matches!(name, "sin" | "cos" | "atan2" | "sqrt");
                    return call.arguments().nodes().iter().all(|&arg| {
                        self.kind_at(arg) == ValueKind::Number && self.graphics_value(arg, inputs)
                    });
                }
                inputs.unknown = true;
                self.dependencies(node, &mut Sources::default()).is_some()
            }
            CallExpression => {
                inputs.unknown = true;
                self.dependencies(node, &mut Sources::default()).is_some()
            }
            _ => false,
        }
    }

    // A whole frame, unlike <canvas>, has a known background and painter order.
    // Never try to infer ownership across hand-written begin/draw/present calls.
    pub(super) fn jsx_scene(&mut self, target: &str, node: Ast) -> Result<String> {
        let root = self.element(super::unparenthesized(node))?;
        if root.name.text() != "scene" {
            return Err(self.error(node, "present expects an inline <scene clear=...>"));
        }
        root.allow(self, &["clear", "redraw"])?;
        let clear = self.color(root.require(self, "clear")?, false)?;
        let auto = match root.get("redraw") {
            None => true,
            Some(v) if v.kind() == Kind::StringLiteral && v.text() == "auto" => true,
            Some(v) if v.kind() == Kind::StringLiteral && v.text() == "full" => false,
            Some(v) => return Err(self.error(v, "redraw must be a literal auto or full")),
        };
        let mut tree = Tree {
            canvas: true,
            tiles: auto.then(Tiles::default),
            ..Default::default()
        };
        for &child in &root.children {
            self.widget(child, None, &mut tree)?;
        }
        Ok(self.submit_frame(target, &clear, tree, auto, false))
    }

    fn submit_frame(
        &mut self,
        target: &str,
        clear: &str,
        tree: Tree,
        auto: bool,
        scoped: bool,
    ) -> String {
        let paint = if let Some(tiles) = tree.tiles {
            self.scenes = true;
            if tiles.mixed {
                format!("jsx_screen.mixed({clear}, {})?.await?", tiles.array())
            } else {
                format!("jsx_screen.scene({clear}, &{})?.await?", tiles.array())
            }
        } else {
            let reason = if !auto {
                "forced_full"
            } else if tree.dynamic {
                "dynamic_drawing"
            } else if tree.expanded > Tiles::LIMIT {
                "command_budget_exceeded"
            } else {
                "unproven_expression"
            };
            let count = if tree.dynamic {
                "None".into()
            } else {
                format!("Some({})", tree.expanded)
            };
            let draw = tree.paint.join("\n");
            if scoped {
                format!("jsx_screen.paint_frame({clear}, {count}, {reason:?}, || -> sdk::Result<()> {{ {draw} Ok(()) }})?; jsx_screen.present().await?")
            } else {
                format!("jsx_screen.begin({clear})?; jsx_screen.report_plan({count},Some({reason:?})); {draw} jsx_screen.present().await?")
            }
        };
        format!("{{ let jsx_screen=&({target}); {paint} }}")
    }

    pub(super) fn jsx_canvas(&mut self, node: Ast) -> Result<String> {
        let root = self.element(node)?;
        if root.name.text() != "canvas" {
            return Err(self.error(
                node,
                "use the result of a view; only <canvas> is a drawing statement",
            ));
        }
        root.allow(self, &["screen", "touch", "hitTest"])?;
        let mut tree = Tree {
            canvas: true,
            interactive: root.get("touch").is_some(),
            ..Default::default()
        };
        if tree.interactive != root.get("hitTest").is_some() {
            return Err(self.error(node, "touch and hitTest must be supplied together"));
        }
        let mut code = String::from("{ ");
        for &(name, expr) in &root.props {
            let value = match name {
                "screen" if self.kind_at(expr) == ValueKind::Screen => {
                    if let Some(local) = self.immutable_local(expr) {
                        format!("&{local}")
                    } else {
                        format!("&({})", self.expression(expr)?)
                    }
                }
                "touch" if self.kind_at(expr) == ValueKind::Record => self.expression(expr)?,
                "hitTest" if self.kind_at(expr) == ValueKind::Bool => self.expression(expr)?,
                _ => {
                    return Err(
                        self.error(expr, "expected SDK screen, touch record or hitTest flag")
                    )
                }
            };
            code.push_str(&format!("let jsx_{name}={value}; "));
        }
        for &child in &root.children {
            self.widget(child, None, &mut tree)?;
        }
        if tree.paint.is_empty() {
            return Err(self.error(node, "empty canvas"));
        }
        if tree.interactive {
            if tree.taps.is_empty() {
                return Err(self.error(node, "hitTest requires at least one pad with onTap"));
            }
            code.push_str(&format!(
                "if jsx_hitTest {{ {} }} else {{ {} }}",
                tree.taps.join(" else "),
                tree.paint.join("\n")
            ));
        } else {
            code.push_str(&tree.paint.join("\n"));
        }
        Ok(code + " }")
    }

    // Only the selected leaf becomes a view snapshot. Never borrow a
    // transient String or evaluate a cold branch to discover its contents.
    fn view_text(&mut self, expr: Ast) -> Result<String> {
        self.jsx_text(expr, false)
    }

    // Synchronous paint consumes the text during this call. Only borrow
    // immutable storage. A later prop may change a mutable binding.
    fn jsx_text(&mut self, expr: Ast, paint: bool) -> Result<String> {
        let expr = super::unparenthesized(expr);
        if paint && self.kind_at(expr) == ValueKind::Text {
            let mut local = self.immutable_local(expr);
            if expr.kind() == Kind::PropertyAccessExpression
                && !expr.flags().intersects(super::NodeFlags::OptionalChain)
            {
                let access = expr.as_property_access_expression();
                let base = access.expression();
                let field = access.name().text();
                if self.kind_at(base) == ValueKind::Record && field_name(field) {
                    if let Some(owner) = self.immutable_local(base) {
                        let ty = self.checker.get_type_at_location(base);
                        let ty = self.field_type(ty, field, expr)?;
                        if self.optional_inner(ty).is_none() && self.kind(ty) == ValueKind::Text {
                            local = Some(format!("{owner}.f_{field}"));
                        }
                    }
                }
            }
            if let Some(name) = local {
                return Ok(format!("alloc::borrow::Cow::Borrowed({name}.as_str())"));
            }
        }
        match expr.kind() {
            Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral => {
                Ok(format!("alloc::borrow::Cow::Borrowed({:?})", expr.text()))
            }
            Kind::ConditionalExpression => {
                let branch = expr.as_conditional_expression();
                let condition = self.condition(branch.condition())?;
                let yes = self.jsx_text(branch.when_true(), paint)?;
                let no = self.jsx_text(branch.when_false(), paint)?;
                Ok(format!("if {condition} {{ {yes} }} else {{ {no} }}"))
            }
            _ => Ok(format!(
                "alloc::borrow::Cow::Owned({})",
                self.expression(expr)?
            )),
        }
    }

    fn widget(&mut self, node: Ast, slot: Option<Bounds>, tree: &mut Tree) -> Result<()> {
        let mut e = self.element(node)?;
        if !tree.forwarded.is_empty() {
            for (_, v) in &mut e.props {
                if let Some(arg) = tree.forwarded.get(v) {
                    *v = *arg;
                }
            }
        }
        let tag = e.name.text();
        if tree.canvas && tag.starts_with(char::is_uppercase) {
            if slot.is_some() || tree.interactive || !e.children.is_empty() {
                return Err(self.error(
                    node,
                    "use a self-closing graphics component outside layouts and hit testing",
                ));
            }
            let symbol = self.symbol(e.name)?;
            let decl = self
                .graphics
                .get(&symbol)
                .ok_or_else(|| {
                    self.error(
                        e.name,
                        "expected a graphics function marked : Draw or returning a JSX fragment",
                    )
                })?
                .decl;
            let props = self.component_props(&e, decl)?;
            if let Some(count) = self.graphics[&symbol].expanded {
                tree.expanded = tree.expanded.saturating_add(count);
            } else {
                tree.dynamic = true;
            }
            if let Some(tiles) = &mut tree.tiles {
                if !e.props.iter().all(|&(_, v)| self.tile_value(v))
                    || !self.graphics[&symbol]
                        .tiles
                        .as_ref()
                        .is_some_and(|group| tiles.append(group, &props))
                {
                    tree.tiles = None;
                }
            }
            tree.paint.push(format!(
                "{}(jsx_screen, {props})?;",
                self.bindings[&symbol].name
            ));
            return Ok(());
        }
        if !tree.canvas && slot.is_none() && tag.starts_with(char::is_uppercase) {
            if tree.clicks.is_some() {
                return Err(self.error(
                    node,
                    "for function components pass a named action handler to runView",
                ));
            }
            tree.widgets
                .push(Widget::Component(self.component(&e)?, node));
            return Ok(());
        }
        if slot.is_some() && BOX.iter().any(|k| e.get(k).is_some()) {
            return Err(self.error(node, "layout children inherit their bounds"));
        }
        if matches!(tag, "grid" | "column" | "row") {
            return self.layout(&e, slot, tree);
        }
        if !e.children.is_empty() && tag != "canvas" {
            return Err(self.error(node, "leaf widgets take text as an attribute, not children"));
        }
        let allowed: &[&str] = match (tree.canvas, tag) {
            (false, "canvas") => &["key", "clear"],
            (false, "label") => &["key", "text"],
            (false, "button") => &["key", "text", "onClick"],
            (false, "switch") => &["key", "checked", "onChange"],
            (false, "slider") => &["key", "value", "onChange"],
            (false, "progress") => &["key", "value"],
            (false, "image") => &["key", "src"],
            (false, "icon") => &["key", "glyph"],
            (true, "line") if slot.is_none() => &["color"],
            (true, "triangle") if slot.is_none() => &["fill"],
            (true, "rect") => &["fill", "radius"],
            (true, "pad") => &[
                "fill", "radius", "text", "fontSize", "color", "insetX", "insetY", "onTap",
            ],
            (true, "text") if slot.is_none() => &["text", "fontSize", "color"],
            _ => {
                return Err(self.error(
                    node,
                    format!("unsupported <{tag}> in this layout or backend"),
                ))
            }
        };
        let bounds = match tag {
            "text" => &BOX[..2],
            "line" => &["x0", "y0", "x1", "y1"],
            "triangle" => &["x0", "y0", "x1", "y1", "x2", "y2"],
            _ => &BOX[..],
        };
        e.allow(self, &[allowed, bounds].concat())?;
        if slot.is_none() {
            for key in bounds {
                e.require(self, key)?;
            }
        }
        // Bind in source order, once, even for properties used by both pad primitives.
        let mut out = String::from("{ ");
        if let Some(rect) = slot {
            for (name, v) in BOX.iter().zip(rect) {
                out.push_str(&format!("let p_{name}={v}_f64; "));
            }
        }
        for &(name, expr) in &e.props {
            if matches!(name, "width" | "height")
                && expr.kind() == Kind::NumericLiteral
                && expr.text() == "0"
            {
                return Err(self.error(expr, "width and height must be positive"));
            }
            let value = match name {
                "color" | "fill" | "clear" => self.color(expr, false)?,
                "src" => continue,
                "glyph" => {
                    if expr.kind() != Kind::StringLiteral || expr.text().chars().count() != 1 {
                        return Err(self.error(expr, "icon requires one literal glyph"));
                    }
                    self.view_text(expr)?
                }
                "value"
                    if expr.kind() == Kind::NumericLiteral
                        && !expr.text().parse::<u8>().is_ok_and(|v| v <= 100) =>
                {
                    return Err(self.error(expr, "expected a value in 0..100"))
                }
                "onTap" => continue,
                "onClick" if tree.clicks.is_some() => {
                    let key = e.require(self, "key")?;
                    if key.kind() != Kind::StringLiteral {
                        return Err(self.error(key, "expected a literal view key"));
                    }
                    let handler = self.handler(expr)?;
                    tree.clicks
                        .as_mut()
                        .unwrap()
                        .push(format!("{:?} => ({handler})(),", key.text()));
                    self.view_text(key)?
                }
                "onClick" if expr.kind() == Kind::ArrowFunction => {
                    return Err(self.error(
                        expr,
                        "inline onClick requires runView(() => <view>...</view>)",
                    ))
                }
                "key" | "onClick" | "onChange" => {
                    if expr.kind() != Kind::StringLiteral || expr.text().is_empty() {
                        return Err(
                            self.error(expr, "keys and actions must be nonempty string literals")
                        );
                    }
                    if name == "key" && !tree.keys.insert(expr.text().to_owned()) {
                        return Err(self.error(expr, "duplicate view key"));
                    }
                    self.view_text(expr)?
                }
                "text" => self.jsx_text(expr, tree.canvas)?,
                _ => self.expression(expr)?,
            };
            if tree.canvas && name == "text" {
                out.push_str(&format!(
                    "let p_text: alloc::borrow::Cow<'_, str>={value}; "
                ));
            } else {
                out.push_str(&format!("let p_{name}={value}; "));
            }
        }
        if !tree.canvas {
            for &prop in allowed {
                e.require(self, prop)?;
            }
            if tag == "canvas" {
                return self.embedded_canvas(&e, out, tree);
            }
            let (kind, text, click, value) = match tag {
                "label" => ("Label", "p_text", "None", "0."),
                "button" => ("Button", "p_text", "Some(p_onClick)", "0."),
                "switch" => (
                    "Switch",
                    "Default::default()",
                    "Some(p_onChange)",
                    "if p_checked {1.}else{0.}",
                ),
                "slider" => (
                    "Slider",
                    "Default::default()",
                    "Some(p_onChange)",
                    "p_value",
                ),
                "progress" => ("Progress", "Default::default()", "None", "p_value"),
                "icon" => ("Icon", "p_glyph", "None", "0."),
                "image" => ("Image", "Default::default()", "None", "0."),
                _ => unreachable!(),
            };
            out.push_str(&format!(
                "sdk::view::Node::from_parts(p_key,{text},[p_x,p_y,p_width,p_height],{click})?"
            ));
            let style = tree.theme.style;
            if style != Default::default() || !matches!(tag, "label" | "button") {
                self.services.standard.insert("view.controls".into());
                let image = if tag == "image" {
                    self.pixels(e.require(self, "src")?)?
                } else {
                    Vec::new()
                };
                let embedts_device::view_wire::Style {
                    color,
                    accent,
                    font,
                    radius,
                } = style;
                out.push_str(&format!(
                    ".styled(&sdk::view::Appearance{{kind:sdk::view::Kind::{kind},\
                     style:sdk::view::Style{{color:{color},accent:{accent},font:{font},radius:{radius}}},\
                     image:&{image:?}}},{value})?"
                ));
            }
            out.push_str(" }");
            let mut sources = Sources::default();
            let deps = (tree.page
                && e.props
                    .iter()
                    .all(|&(_, expr)| self.dependencies(expr, &mut sources).is_some()))
            .then_some(sources);
            tree.widgets.push(Widget::Node(out, deps));
            return Ok(());
        }
        tree.expanded = tree
            .expanded
            .saturating_add(if tag == "pad" { 2 } else { 1 });
        // Build both alternatives in the compiler. Evaluation and validation
        // use the same source-ordered bindings, once, in the chosen path.
        let mut options = String::new();
        if e.get("fontSize").is_some() {
            options.push_str("size:p_fontSize,");
        }
        if e.get("color").is_some() {
            options.push_str("color:p_color,");
        }
        let positions = match tag {
            "line" => "p_x0,p_y0,p_x1,p_y1",
            "triangle" => "p_x0,p_y0,p_x1,p_y1,p_x2,p_y2",
            _ => "",
        };
        if let Some(tiles) = &mut tree.tiles {
            if tag != "pad"
                && tiles.count < Tiles::LIMIT
                && e.props.iter().all(|&(_, v)| self.tile_value(v))
            {
                let cmd = match tag {
                    "line" => format!("Primitive::line([{positions}],p_color)?"),
                    "triangle" => format!("Primitive::triangle([{positions}],p_fill)?"),
                    "text" => format!("Primitive::text(p_x,p_y,p_text.into_owned(),sdk::TextOptions{{{options}..sdk::TextOptions::default()}})?"),
                    "rect" if e.get("radius").is_some() => "Primitive::rounded([p_x,p_y,p_width,p_height,p_radius],p_fill)?".into(),
                    "rect" => "Tile::new(p_x,p_y,p_width,p_height,p_fill)?.into()".into(),
                    _ => unreachable!(),
                };
                tiles.mixed |= tag != "rect" || e.get("radius").is_some();
                tiles.push(&format!("{out} sdk::scene::{cmd} }}"));
            } else {
                tree.tiles = None;
            }
        }
        if matches!(tag, "line" | "triangle") {
            if tag == "line" {
                e.require(self, "color")?;
                out.push_str(&format!("jsx_screen.line({positions},p_color)?; }}"));
            } else {
                e.require(self, "fill")?;
                out.push_str(&format!(
                    "jsx_screen.fill_triangle([{positions}],p_fill)?; }}"
                ));
            }
            tree.paint.push(out);
            return Ok(());
        }
        if tag != "text" {
            e.require(self, "fill")?;
            if e.get("radius").is_some() {
                out.push_str(
                    "jsx_screen.fill_round_rect(p_x,p_y,p_width,p_height,p_radius,p_fill)?; ",
                );
            } else {
                out.push_str("jsx_screen.fill_rect(p_x,p_y,p_width,p_height,p_fill)?; ");
            }
        }
        if tag != "rect" {
            e.require(self, "text")?;
            let x = if e.get("insetX").is_some() {
                "p_x+p_insetX"
            } else {
                "p_x"
            };
            let y = if e.get("insetY").is_some() {
                "p_y+p_insetY"
            } else {
                "p_y"
            };
            out.push_str(&format!("jsx_screen.text_ref({x},{y},&p_text,sdk::TextOptions{{{options}..sdk::TextOptions::default()}})?; "));
        }
        tree.paint.push(out + "}");
        if let Some(cb) = e.get("onTap") {
            if !tree.interactive {
                return Err(self.error(cb, "onTap requires touch and hitTest"));
            }
            let callback = self.handler(cb)?;
            let [x, y, w, h] = match slot {
                Some(rect) => rect,
                None => self.fixed_bounds(&e)?,
            };
            let inside = |edge: &str| {
                format!("jsx_touch.f_{edge}X >= {x}_f64 && jsx_touch.f_{edge}X < {}_f64 && jsx_touch.f_{edge}Y >= {y}_f64 && jsx_touch.f_{edge}Y < {}_f64",x+w,y+h)
            };
            tree.taps.push(format!(
                "if {} && {} {{ ({callback})()?; }}",
                inside("start"),
                inside("end")
            ));
        }
        Ok(())
    }

    // Only fold representable integer literals and literal colors. Anything
    // else must still evaluate and validate at its original paint position.
    fn paint_literal(rect: &Element) -> Option<String> {
        let number = |name| {
            let value = super::unparenthesized(rect.get(name)?);
            match value.kind() {
                Kind::NumericLiteral => value.text().parse::<i32>().ok(),
                Kind::PrefixUnaryExpression => {
                    let unary = value.as_prefix_unary_expression();
                    if unary.operator() != Kind::MinusToken
                        || unary.operand().kind() != Kind::NumericLiteral
                    {
                        return None;
                    }
                    unary.operand().text().parse::<i32>().ok()?.checked_neg()
                }
                _ => None,
            }
        };
        let x = i16::try_from(number("x")?).ok()?;
        let y = i16::try_from(number("y")?).ok()?;
        let w = u16::try_from(number("width")?).ok()?;
        let h = u16::try_from(number("height")?).ok()?;
        let fill = super::unparenthesized(rect.get("fill")?);
        if !matches!(
            fill.kind(),
            Kind::StringLiteral | Kind::NoSubstitutionTemplateLiteral
        ) {
            return None;
        }
        let color = super::color::parse(fill.text())?;
        Some(format!(
            "sdk::view::Paint::literal({x},{y},{w},{h},{color})"
        ))
    }

    // A child of View is a single passive native widget, not an implicit
    // screen.open(). Keep the parent and all rects in the same signal guard.
    fn embedded_canvas(&mut self, e: &Element, mut out: String, tree: &mut Tree) -> Result<()> {
        if e.children.len() > embedts_device::view_wire::RECTS_MAX {
            return Err(self.error(e.node, "embedded canvas supports at most 32 rectangles"));
        }
        self.services.standard.insert("view.canvas".into());
        let mut sources = Sources::default();
        let mut tracked = tree.page
            && e.props
                .iter()
                .all(|&(_, v)| self.dependencies(v, &mut sources).is_some());
        out.push_str(&format!(
            "let mut list=sdk::view::Paint::new(p_clear, {})?; ",
            e.children.len()
        ));
        let mut run = Vec::new();
        let flush = |out: &mut String, run: &mut Vec<String>| {
            if !run.is_empty() {
                out.push_str(&format!(
                    "list.append_static(const {{ &[{}] }})?; ",
                    run.join(",")
                ));
                run.clear();
            }
        };
        for &child in &e.children {
            let r = self.element(child)?;
            if r.name.text() != "rect" || !r.children.is_empty() {
                return Err(self.error(child, "embedded canvas accepts only flat <rect> children"));
            }
            let fields = ["x", "y", "width", "height", "fill"];
            r.allow(self, &fields)?;
            for field in fields {
                r.require(self, field)?;
            }
            if let Some(literal) = Self::paint_literal(&r) {
                run.push(literal);
                continue;
            }
            flush(&mut out, &mut run);
            out.push_str("{ ");
            for &(name, expr) in &r.props {
                tracked = tracked && self.dependencies(expr, &mut sources).is_some();
                let v = if name == "fill" {
                    self.color(expr, false)?
                } else {
                    self.expression(expr)?
                };
                out.push_str(&format!("let p_{name}={v}; "));
            }
            out.push_str("list.rect(p_x,p_y,p_width,p_height,p_fill)?; } ");
        }
        flush(&mut out, &mut run);
        out.push_str("sdk::view::Node::from_parts(p_key,Default::default(),[p_x,p_y,p_width,p_height],None)?.painted(list)? }");
        tree.widgets
            .push(Widget::Node(out, tracked.then_some(sources)));
        Ok(())
    }

    fn fixed_bounds(&self, e: &Element) -> Result<Bounds> {
        let mut b = [0; 4];
        for (n, k) in b.iter_mut().zip(BOX) {
            *n = e.number(self, k, None)?;
        }
        if b[2] == 0 || b[3] == 0 {
            return Err(self.error(e.node, "layout requires positive dimensions"));
        }
        Ok(b)
    }

    fn layout(&mut self, e: &Element, slot: Option<Bounds>, tree: &mut Tree) -> Result<()> {
        let tag = e.name.text();
        let mut allowed = BOX.to_vec();
        allowed.extend(["gap", "padding"]);
        if tag == "grid" {
            allowed.extend(["columns", "rowGap"]);
        }
        e.allow(self, &allowed)?;
        let [x, y, w, h] = match slot {
            Some(b) => b,
            None => self.fixed_bounds(e)?,
        };
        let count = e.children.len() as i32;
        let cols = match tag {
            "row" => count,
            "grid" => e.number(self, "columns", None)?,
            _ => 1,
        };
        if count == 0 || count > 65535 || cols < 1 || cols > count {
            return Err(self.error(
                e.node,
                "expected 1..65535 children and 1..childCount columns",
            ));
        }
        let gap = e.number(self, "gap", Some(tree.theme.gap))?;
        let row_gap = e.number(self, "rowGap", Some(gap))?;
        let padding = e.number(self, "padding", Some(tree.theme.padding))?;
        let rows = (count + cols - 1) / cols;
        let axis = |len: i32, n: i32, gap: i32| -> Result<(i32, i32)> {
            let space = i64::from(len - 2 * padding) - i64::from(n - 1) * i64::from(gap);
            if space < i64::from(n) {
                return Err(self.error(e.node, "padding and gaps leave no space for layout"));
            }
            Ok((space as i32 / n, space as i32 % n))
        };
        let (cw, rx) = axis(w, cols, gap)?;
        let (ch, ry) = axis(h, rows, row_gap)?;
        for (index, &child) in e.children.iter().enumerate() {
            let c = index as i32 % cols;
            let r = index as i32 / cols;
            // Assign leftover pixels to the first rows/columns. No rounding drift.
            let rect = [
                x + padding + c * (cw + gap) + c.min(rx),
                y + padding + r * (ch + row_gap) + r.min(ry),
                cw + i32::from(c < rx),
                ch + i32::from(r < ry),
            ];
            self.widget(child, Some(rect), tree)?;
        }
        Ok(())
    }
}
