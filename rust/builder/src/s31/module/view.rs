//! Lower keyed views to the binary foreground View service.
use super::{Array, Context, Host, Result};
use crate::{
    number::i32_value,
    view_wire::{self as wire, Change, WidgetSpec},
};
use alloc::{rc::Rc, string::String, vec::Vec};
use core::cell::RefCell;

#[derive(Clone)]
pub struct Node {
    key: String,
    text: String,
    position: [i32; 2],
    size: [i32; 2],
    click: Option<String>,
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
        })
    }
}

#[derive(Clone)]
pub struct Mounted(Rc<RefCell<Vec<Node>>>);

async fn apply(host: &impl Host, request: &[u8]) -> Result<()> {
    if !host.request_view(request).await?.is_empty() {
        return Err("expected an empty view reply".into());
    }
    Ok(())
}

pub async fn mount<H: Host>(sdk: &Context<'_, H>, view: Array<Node>) -> Result<Mounted> {
    let nodes = view.into_vec();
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
    Ok(Mounted(Rc::new(RefCell::new(nodes))))
}

pub async fn render<H: Host>(
    sdk: &Context<'_, H>,
    mounted: Mounted,
    view: Array<Node>,
) -> Result<()> {
    let next = view.into_vec();
    let request =
        {
            let current = mounted.0.borrow();
            if current.len() != next.len()
                || current
                    .iter()
                    .zip(&next)
                    .any(|(old, new)| old.key != new.key || old.click != new.click)
            {
                return Err("render requires the mounted view's ordered keys and actions".into());
            }
            wire::encode_render(current.iter().zip(&next).enumerate().map(
                |(index, (old, new))| Change {
                    index: index as u8,
                    position: (old.position != new.position).then_some(new.position),
                    size: (old.size != new.size).then_some(new.size),
                    text: (old.text != new.text).then_some(new.text.as_str()),
                },
            ))?
        };
    if let Some(request) = request {
        apply(sdk.host, &request).await?;
        mounted.0.replace(next);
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
    let events = sdk.host.request_view(&[wire::POLL_ACTIONS]).await?;
    if events.len() > wire::EVENTS_MAX {
        return Err("view reply exceeds its event limit".into());
    }
    let nodes = mounted.0.borrow();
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
