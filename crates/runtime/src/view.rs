//! Lower keyed views to the binary foreground View service.
use super::{Array, Context, Host, Result};
pub use crate::view_wire::{Appearance, Kind, Style};
use crate::{
    number::i32_value,
    view_wire::{self as wire, Change, WidgetSpec},
};
use alloc::{borrow::Cow, rc::Rc, string::String, vec::Vec};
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
    key: Cow<'static, str>,
    text: Cow<'static, str>,
    position: [i32; 2],
    size: [i32; 2],
    click: Option<Cow<'static, str>>,
    scope: Option<Rc<Scope>>,
    appearance: Option<&'static Appearance<'static>>,
    value: u8,
    #[cfg(feature = "view-canvas")]
    canvas: Option<Rc<wire::Canvas>>,
}

impl Node {
    pub fn new(key: String, text: String, bounds: [f64; 4], click: Option<String>) -> Result<Self> {
        Self::from_parts(key.into(), text.into(), bounds, click.map(Cow::Owned))
    }

    // TSX literals live in the application image. A computed String still
    // moves into the snapshot, which may outlive both render and host awaits.
    pub fn from_parts(
        key: Cow<'static, str>,
        text: Cow<'static, str>,
        bounds: [f64; 4],
        click: Option<Cow<'static, str>>,
    ) -> Result<Self> {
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
            appearance: None,
            value: 0,
            #[cfg(feature = "view-canvas")]
            canvas: None,
        })
    }
    // Literal style and pixel tables reside in the application image, not in
    // every frame's heap allocations. Plain labels/buttons need no table.
    pub fn styled(mut self, appearance: &'static Appearance<'static>, value: f64) -> Result<Self> {
        if !(0.0..=100.0).contains(&value) || (value as u8) as f64 != value {
            return Err("expected an integer control value in 0..100".into());
        }
        self.value = value as u8;
        appearance.kind.validate(self.value)?;
        self.appearance = Some(appearance);
        Ok(self)
    }
    #[cfg(feature = "view-canvas")]
    pub fn painted(mut self, list: Paint) -> Result<Self> {
        wire::Canvas::bounds(Some(self.position), Some(self.size))?;
        self.appearance = Some(&Appearance {
            kind: Kind::Canvas,
            style: Style {
                color: 0,
                accent: 0,
                font: 0,
                radius: 255,
            },
            image: &[],
        });
        self.canvas = Some(Rc::new(list.0));
        Ok(self)
    }
    fn canvas(&self) -> Option<&Rc<wire::Canvas>> {
        #[cfg(feature = "view-canvas")]
        {
            self.canvas.as_ref()
        }
        #[cfg(not(feature = "view-canvas"))]
        {
            None
        }
    }
    fn appearance(&self) -> Appearance<'static> {
        self.appearance.copied().unwrap_or_else(|| Appearance {
            kind: if self.click.is_some() {
                Kind::Button
            } else {
                Kind::Label
            },
            ..Default::default()
        })
    }
}

/// Build a bounded local display list, never a second pixel plane. AOT emits
/// consecutive literal rectangles in read-only blocks. Dynamic rectangles
/// still use the checked append path at their original painter positions.
#[cfg(feature = "view-canvas")]
pub struct Paint(wire::Canvas);
#[cfg(feature = "view-canvas")]
impl Paint {
    const fn rgb565(c: u32) -> u16 {
        (((c >> 8) & 0xf800) | ((c >> 5) & 0x07e0) | ((c >> 3) & 0x1f)) as u16
    }

    #[doc(hidden)]
    pub const fn literal(x: i16, y: i16, width: u16, height: u16, color: u32) -> wire::Rect {
        wire::Rect {
            x,
            y,
            width,
            height,
            rgb565: Self::rgb565(color),
        }
    }

    #[doc(hidden)]
    pub fn append_static(&mut self, rects: &'static [wire::Rect]) -> Result<()> {
        if rects.len() > wire::RECTS_MAX - self.0.rects.len() {
            return Err("too many canvas rectangles".into());
        }
        self.0.rects.extend_from_slice(rects);
        Ok(())
    }

    pub fn new(clear: f64, count: usize) -> Result<Self> {
        if count > wire::RECTS_MAX {
            return Err("too many canvas rectangles".into());
        }
        Ok(Self(wire::Canvas {
            clear: Self::rgb565(super::u32_value(clear)?),
            rects: Vec::with_capacity(count),
        }))
    }
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: f64) -> Result<()> {
        if self.0.rects.len() >= wire::RECTS_MAX {
            return Err("too many canvas rectangles".into());
        }
        let err = "canvas rectangle requires i16 coordinates and u16 extents";
        self.0.rects.push(wire::Rect {
            x: i32_value(x)?.try_into().map_err(|_| err)?,
            y: i32_value(y)?.try_into().map_err(|_| err)?,
            width: i32_value(w)?.try_into().map_err(|_| err)?,
            height: i32_value(h)?.try_into().map_err(|_| err)?,
            rgb565: Self::rgb565(super::u32_value(color)?),
        });
        Ok(())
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
    if nodes.iter().any(|n| n.appearance().kind.interactive()) {
        return Err("value controls require runPage".into());
    }
    mount_nodes(sdk, nodes).await
}

async fn mount_nodes<H: Host>(sdk: &Context<'_, H>, nodes: Vec<Node>) -> Result<Mounted> {
    let request = wire::encode_mount(nodes.iter().map(|node| WidgetSpec {
        appearance: node.appearance(),
        canvas: node.canvas().cloned(),
        value: node.value,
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
    drop(mounted.nodes()?);
    let events = sdk.host.request_view(&[wire::POLL_ACTIONS]).await?;
    let nodes = mounted.nodes()?;
    // The caller may retain this array beyond unmount.
    let names = button_actions(&nodes, &events)?.map(String::from).collect();
    Ok(Array::from_vec(names))
}

// Validate the entire batch before yielding any names. The two synchronous
// passes share one snapshot, even when multiple buttons use the same action.
fn button_actions<'a>(
    nodes: &'a [Node],
    events: &'a [u8],
) -> Result<impl Iterator<Item = &'a str>> {
    if events.len() > wire::EVENTS_MAX {
        return Err("view reply exceeds its event limit".into());
    }
    for &index in events {
        if nodes
            .get(index as usize)
            .and_then(|n| n.click.as_ref())
            .is_none()
        {
            return Err("invalid view action index".into());
        }
    }
    Ok(events
        .iter()
        .map(|&index| nodes[index as usize].click.as_deref().unwrap()))
}

// Keep diff encoding off the page poller's stack during action dispatch.
#[inline(never)]
fn updates<'a>(
    current: &[Node],
    edits: impl Iterator<Item = (usize, &'a Node)> + Clone,
) -> Result<Option<Vec<u8>>> {
    for (index, new) in edits.clone() {
        let old = current.get(index).ok_or("unknown view node")?;
        if old.key != new.key
            || old.click != new.click
            || old.scope != new.scope
            || old.appearance != new.appearance
        {
            return Err("render requires the mounted view's ordered keys and actions".into());
        }
    }
    Ok(wire::encode_render(edits.map(|(index, new)| {
        let old = &current[index];
        Change {
            index: index as u8,
            canvas: new.canvas().filter(|c| Some(*c) != old.canvas()).cloned(),
            value: (old.value != new.value).then_some(new.value),
            position: (old.position != new.position).then_some(new.position),
            size: (old.size != new.size).then_some(new.size),
            text: (old.text != new.text).then_some(new.text.as_ref()),
        }
    }))?)
}

/// Flat, known-length pages submit only invalidated nodes. Unknown shapes
/// (including function components) retain full ordered-key validation.
pub enum Frame {
    Full(Array<Node>),
    // In ascending bit order. A complete patch is already the owned mount
    // buffer: keep it, rather than allocating a second copy of every node.
    Patch(u32, Vec<Node>),
}
impl Frame {
    fn initial(self) -> Result<Vec<Node>> {
        match self {
            Self::Full(nodes) => Ok(nodes.into_vec()),
            Self::Patch(mask, nodes)
                if mask.trailing_ones() as usize == nodes.len()
                    && mask.count_ones() as usize == nodes.len() =>
            {
                Ok(nodes)
            }
            Self::Patch(..) => Err("incomplete initial page".into()),
        }
    }
    async fn submit<H: Host>(self, sdk: &Context<'_, H>, mounted: &Mounted) -> Result<()> {
        match self {
            Self::Full(view) => render(sdk, mounted.clone(), view).await,
            Self::Patch(mut mask, edits) => {
                if mask.count_ones() as usize != edits.len() {
                    return Err("invalid view patch".into());
                }
                if edits.is_empty() {
                    return Ok(());
                }
                let indices = core::iter::from_fn(move || {
                    if mask == 0 {
                        return None;
                    }
                    let index = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    Some(index)
                });
                let request = updates(&mounted.nodes()?, indices.clone().zip(&edits))?;
                if let Some(request) = request {
                    apply(sdk.host, &request).await?;
                    let mut guard = mounted.0.borrow_mut();
                    let current = guard.as_mut().ok_or("unmounted page")?;
                    for (index, node) in indices.zip(edits) {
                        current[index] = node;
                    }
                }
                Ok(())
            }
        }
    }
}

// Poll in pairs only for pages with value-bearing controls. Track the actual
// host value, so a handler can reject a change by leaving its signal alone.
fn dispatch_values(
    events: &[u8],
    mounted: &Mounted,
    action: &impl Fn(&str, f64) -> Result<()>,
) -> Result<u32> {
    let (pairs, remainder) = events.as_chunks::<2>();
    if !remainder.is_empty() || pairs.len() > wire::EVENTS_MAX {
        return Err("invalid view event batch".into());
    }
    let mut guard = mounted.0.borrow_mut();
    let nodes = guard.as_mut().ok_or("unmounted page")?;
    for &[index, value] in pairs {
        let node = nodes
            .get(index as usize)
            .ok_or("invalid view action index")?;
        if node.click.is_none() {
            return Err("inert widget event".into());
        }
        node.appearance().kind.validate(value)?;
    }
    let mut changed = 0u32;
    for &[index, value] in pairs {
        let node = &mut nodes[index as usize];
        if node.value != value {
            changed |= 1u32 << index;
        }
        node.value = value;
        action(node.click.as_deref().unwrap(), value.into())?;
    }
    Ok(changed)
}

/// A bounded page lifetime. `wake` is the app's async event/timer/device
/// boundary. No callback or pending future escapes the owner task.
pub async fn run_page<H: Host>(
    sdk: &Context<'_, H>,
    view: impl FnMut(u32) -> Result<Frame>,
    action: impl Fn(String, f64) -> Result<()>,
    wake: impl AsyncFn() -> Result<bool>,
) -> Result<()> {
    run_page_borrowed(sdk, view, |name, value| action(name.into(), value), wake).await
}

/// Generated callbacks borrow the mounted name until they return. The owned
/// entry point above remains available to existing Rust callers.
pub async fn run_page_borrowed<H: Host>(
    sdk: &Context<'_, H>,
    mut view: impl FnMut(u32) -> Result<Frame>,
    action: impl Fn(&str, f64) -> Result<()>,
    wake: impl AsyncFn() -> Result<bool>,
) -> Result<()> {
    // Initial invalidation visits every slot, including constant nodes. Later
    // masks contain only native value changes, independent of signal versions.
    let nodes = view(u32::MAX)?.initial()?;
    let values = nodes.iter().any(|n| n.appearance().kind.interactive());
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
            action(enter, 0.)?;
        }
        loop {
            // Finish the batch and release its buffer before suspending in wake.
            let changed = {
                let poll = if values {
                    &[wire::POLL_VALUES]
                } else {
                    &[wire::POLL_ACTIONS]
                };
                let events = sdk.host.request_view(poll).await?;
                if events.is_empty() {
                    0
                } else if values {
                    dispatch_values(&events, &mounted, &action)?
                } else {
                    for name in button_actions(&mounted.nodes()?, &events)? {
                        action(name, 0.)?;
                    }
                    0
                }
            };
            if !wake().await? {
                break Ok(());
            }
            view(changed)?.submit(sdk, &mounted).await?;
        }
    }
    .await;
    // Do not run application callbacks on errors or cancellation. A dropped
    // future cannot await cleanup; the host STOP path always releases the tree.
    let released = unmount(sdk, mounted).await;
    result.and(released)?;
    for (_, exit) in hooks.into_iter().rev() {
        if let Some(exit) = exit {
            action(exit, 0.)?;
        }
    }
    Ok(())
}

pub async fn run<H: Host>(
    sdk: &Context<'_, H>,
    view: impl Fn() -> Result<Array<Node>>,
    on_action: impl Fn(String) -> Result<()>,
) -> Result<()> {
    run_borrowed(sdk, view, |name| on_action(name.into())).await
}

pub async fn run_borrowed<H: Host>(
    sdk: &Context<'_, H>,
    view: impl Fn() -> Result<Array<Node>>,
    on_action: impl Fn(&str) -> Result<()>,
) -> Result<()> {
    let mounted = mount(sdk, view()?).await?;
    loop {
        let refresh = {
            let events = sdk.host.request_view(&[wire::POLL_ACTIONS]).await?;
            if events.is_empty() {
                false
            } else {
                for name in button_actions(&mounted.nodes()?, &events)? {
                    on_action(name)?;
                }
                true
            }
        };
        if refresh {
            render(sdk, mounted.clone(), view()?).await?;
        }
        sdk.sleep(20.0).await?;
    }
}

#[cfg(all(test, feature = "view-canvas"))]
#[test]
fn literal_runs_match_checked_paint_and_reject_overflow_atomically() {
    const A: wire::Rect = Paint::literal(-32768, 32767, 65535, 0, 0xff88c9ea);
    const B: wire::Rect = Paint::literal(2, 0, 1, 20, 0x0000ff00);
    let mut fast = Paint::new(0., 32).unwrap();
    fast.append_static(&[A, B]).unwrap();
    fast.rect(4., 1., 3., 4., 255.).unwrap();
    fast.append_static(&[B, A]).unwrap();
    let mut slow = Paint::new(0., 32).unwrap();
    for r in [A, B, Paint::literal(4, 1, 3, 4, 255), B, A] {
        let c = if r == A {
            0xff88c9eau32
        } else if r == B {
            0xff00
        } else {
            255
        };
        slow.rect(
            r.x.into(),
            r.y.into(),
            r.width.into(),
            r.height.into(),
            c.into(),
        )
        .unwrap();
    }
    assert_eq!(fast.0, slow.0);
    assert_eq!(fast.0.rects[1].rgb565, 0x07e0);
    assert!(fast.append_static(&[A; 28]).is_err());
    assert_eq!(fast.0, slow.0);
    fast.append_static(&[A; 27]).unwrap();
    assert!(fast.rect(0., 0., 0., 0., 0.).is_err());
    assert_eq!(fast.0.rects.len(), wire::RECTS_MAX);
}
