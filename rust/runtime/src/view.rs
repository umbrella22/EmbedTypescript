//! Lower keyed views to the binary foreground View service.
use super::{Array, Context, Host, Result};
use crate::{
    number::i32_value,
    view_wire::{self as wire, Change, WidgetSpec},
};
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::{Ref, RefCell};

// A component is flattened into the page. Only components with hooks need
// metadata. Outer scopes precede their children, even at the same first key.
#[derive(PartialEq)]
struct Scope {
    enter: Option<&'static str>,
    exit: Option<&'static str>,
    child: Option<Rc<Scope>>,
}

#[derive(Clone)]
pub struct Node {
    key: String,
    text: String,
    position: [i32; 2],
    size: [i32; 2],
    click: Option<String>,
    scope: Option<Rc<Scope>>,
}

impl Node {
    pub fn new(key: String, text: String, bounds: [f64; 4], click: Option<String>) -> Result<Self> {
        let [x, y, width, height] = bounds;
        let size = [i32_value(width)?, i32_value(height)?];
        if size[0] <= 0 || size[1] <= 0 {
            return Err("view bounds require positive width and height".into());
        }
        Ok(Self {
            key,
            text,
            position: [i32_value(x)?, i32_value(y)?],
            size,
            click,
            scope: None,
        })
    }
}

#[derive(Clone)]
pub struct Mounted(Rc<RefCell<Option<Vec<Node>>>>);

impl Mounted {
    fn nodes(&self) -> Result<Ref<'_, Vec<Node>>> {
        Ref::filter_map(self.0.borrow(), Option::as_ref)
            .map_err(|_| "view handle has been unmounted".into())
    }
}

pub fn scope(
    nodes: &mut [Node],
    enter: Option<&'static str>,
    exit: Option<&'static str>,
) -> Result<()> {
    let first = nodes.first_mut().ok_or("empty component scope")?;
    first.scope = Some(Rc::new(Scope {
        enter,
        exit,
        child: first.scope.take(),
    }));
    Ok(())
}

async fn apply(host: &impl Host, request: &[u8]) -> Result<()> {
    if !host.request_view(request).await?.is_empty() {
        return Err("expected an empty view reply".into());
    }
    Ok(())
}

pub async fn mount<H: Host>(sdk: &Context<'_, H>, view: Array<Node>) -> Result<Mounted> {
    let nodes = view.into_vec();
    if nodes.iter().any(|node| node.scope.is_some()) {
        return Err("view lifecycle actions require runPage".into());
    }
    mount_nodes(sdk, nodes).await
}

async fn mount_nodes<H: Host>(sdk: &Context<'_, H>, nodes: Vec<Node>) -> Result<Mounted> {
    let request = wire::encode_mount(nodes.iter().map(|node| WidgetSpec {
        button: node.click.is_some(),
        position: node.position,
        size: node.size,
        text: &node.text,
    }))?;
    for (index, node) in nodes.iter().enumerate() {
        if nodes[..index].iter().any(|other| other.key == node.key) {
            return Err("duplicate view key".into());
        }
    }
    apply(sdk.host, &request).await?;
    Ok(Mounted(Rc::new(RefCell::new(Some(nodes)))))
}

pub async fn unmount<H: Host>(sdk: &Context<'_, H>, mounted: Mounted) -> Result<()> {
    // The owner serializes View operations. A rejected request leaves the
    // previous snapshot available for retry. Invalidate *all* aliases on ACK.
    drop(mounted.nodes()?);
    apply(sdk.host, &[wire::UNMOUNT]).await?;
    mounted.0.take();
    Ok(())
}

pub async fn render<H: Host>(
    sdk: &Context<'_, H>,
    mounted: Mounted,
    view: Array<Node>,
) -> Result<()> {
    let next = view.into_vec();
    let request = {
        let current = mounted.nodes()?;
        if current.len() != next.len() {
            return Err("render requires the mounted view's ordered keys and actions".into());
        }
        updates(&current, next.iter().enumerate())?
    };
    if let Some(request) = request {
        apply(sdk.host, &request).await?;
        mounted.0.replace(Some(next));
    }
    Ok(())
}

pub async fn poll_actions<H: Host>(
    sdk: &Context<'_, H>,
    mounted: Mounted,
) -> Result<Array<String>> {
    Ok(Array::from_vec(drain(sdk, &mounted).await?))
}

async fn drain<H: Host>(sdk: &Context<'_, H>, mounted: &Mounted) -> Result<Vec<String>> {
    drop(mounted.nodes()?);
    let events = sdk.host.request_view(&[wire::POLL_ACTIONS]).await?;
    if events.len() > wire::EVENTS_MAX {
        return Err("view reply exceeds its event limit".into());
    }
    let nodes = mounted.nodes()?;
    let actions = events
        .into_iter()
        .map(|index| {
            nodes
                .get(usize::from(index))
                .and_then(|node| node.click.clone())
                .ok_or_else(|| "invalid view action index".into())
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(actions)
}

fn updates<'a>(
    current: &[Node],
    edits: impl Iterator<Item = (usize, &'a Node)> + Clone,
) -> Result<Option<Vec<u8>>> {
    for (index, new) in edits.clone() {
        let old = current.get(index).ok_or("unknown view node")?;
        if old.key != new.key || old.click != new.click || old.scope != new.scope {
            return Err("render requires the mounted view's ordered keys and actions".into());
        }
    }
    Ok(wire::encode_render(edits.map(|(index, new)| {
        let old = &current[index];
        Change {
            index: index as u8,
            position: (old.position != new.position).then_some(new.position),
            size: (old.size != new.size).then_some(new.size),
            text: (old.text != new.text).then_some(new.text.as_str()),
        }
    }))?)
}

/// Flat, known-length pages submit only invalidated nodes. Unknown shapes
/// (including function components) retain full ordered-key validation.
pub enum Frame {
    Full(Array<Node>),
    Patch(Vec<(usize, Node)>),
}
impl Frame {
    fn initial(self) -> Result<Vec<Node>> {
        match self {
            Self::Full(nodes) => Ok(nodes.into_vec()),
            Self::Patch(edits) => edits
                .into_iter()
                .enumerate()
                .map(|(expected, (index, node))| {
                    if index == expected {
                        Ok(node)
                    } else {
                        Err("incomplete initial page".into())
                    }
                })
                .collect(),
        }
    }
    async fn submit<H: Host>(self, sdk: &Context<'_, H>, mounted: &Mounted) -> Result<()> {
        match self {
            Self::Full(view) => render(sdk, mounted.clone(), view).await,
            Self::Patch(edits) => {
                if edits.is_empty() {
                    return Ok(());
                }
                let request = updates(&mounted.nodes()?, edits.iter().map(|(i, node)| (*i, node)))?;
                if let Some(request) = request {
                    apply(sdk.host, &request).await?;
                    let mut guard = mounted.0.borrow_mut();
                    let current = guard.as_mut().ok_or("unmounted page")?;
                    for (index, node) in edits {
                        current[index] = node;
                    }
                }
                Ok(())
            }
        }
    }
}

/// A bounded page lifetime. `wake` is the app's async event/timer/device
/// boundary. No callback or pending future escapes the owner task.
pub async fn run_page<H: Host>(
    sdk: &Context<'_, H>,
    mut view: impl FnMut() -> Result<Frame>,
    action: impl Fn(String) -> Result<()>,
    wake: impl AsyncFn() -> Result<bool>,
) -> Result<()> {
    let nodes = view()?.initial()?;
    let mut hooks = Vec::new();
    for node in &nodes {
        let mut scope = node.scope.as_deref();
        while let Some(s) = scope {
            hooks.push((s.enter, s.exit));
            scope = s.child.as_deref();
        }
    }
    let mounted = mount_nodes(sdk, nodes).await?;
    let result: Result<()> = async {
        for enter in hooks.iter().filter_map(|hook| hook.0) {
            action(enter.into())?;
        }
        loop {
            for event in drain(sdk, &mounted).await? {
                action(event)?;
            }
            if !wake().await? {
                break Ok(());
            }
            view()?.submit(sdk, &mounted).await?;
        }
    }
    .await;
    // Do not run application callbacks on errors or cancellation. A dropped
    // future cannot await cleanup; the host STOP path always releases the tree.
    let released = unmount(sdk, mounted).await;
    result.and(released)?;
    for (_, exit) in hooks.into_iter().rev() {
        if let Some(exit) = exit {
            action(exit.into())?;
        }
    }
    Ok(())
}

pub async fn run<H: Host>(
    sdk: &Context<'_, H>,
    view: impl Fn() -> Result<Array<Node>>,
    on_action: impl Fn(String) -> Result<()>,
) -> Result<()> {
    let mounted = mount(sdk, view()?).await?;
    loop {
        let actions = drain(sdk, &mounted).await?;
        if !actions.is_empty() {
            for action in actions {
                on_action(action)?;
            }
            render(sdk, mounted.clone(), view()?).await?;
        }
        sdk.sleep(20.0).await?;
    }
}
