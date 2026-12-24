//! Rust implementations of the SDK operations emitted by EmbedTS AOT.
pub use super::abi::Draw;
use super::number::{i32_value, integer_floor_div};
pub use super::number::{remainder, u32_value};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    format,
    rc::Rc,
    string::{String, ToString},
    vec::Vec,
};
use core::{
    cell::{Cell, Ref, RefCell},
    num::NonZeroU32,
};
pub use libm::{atan2, cos, sin, sqrt};
use serde_json::Value;

#[path = "device.rs"]
pub mod device;
#[path = "reactive.rs"]
pub mod reactive;
#[cfg(feature = "scene")]
#[path = "scene.rs"]
pub mod scene;
#[path = "view.rs"]
pub mod view;

pub type Result<T> = core::result::Result<T, String>;

/// A structured failure is opt-in: ordinary calls still return Result<T, String>.
pub enum ServiceFailure {
    Host { message: String, code: Option<i32> },
    Decode(String),
}
impl ServiceFailure {
    pub fn host(message: String) -> Self {
        Self::Host {
            message,
            code: None,
        }
    }

    pub fn parts(self) -> (&'static str, String, Option<i32>) {
        match self {
            Self::Host { message, code } => ("host", message, code),
            Self::Decode(message) => ("decode", message, None),
        }
    }

    pub fn into_message(self) -> String {
        let (_, message, code) = self.parts();
        match code {
            Some(code) => format!("{message} ({code})"),
            None => message,
        }
    }
}

/// Single-instance host. A headless implementation needs no surface, View,
/// transport or device drivers. Missing callbacks fail rather than succeeding
/// silently. An unsupported capability query must return JSON `false`; an
/// unavailable request channel is a transport error, not a negative query.
pub trait Host {
    fn print(&self, text: &str);
    fn now_ms(&self) -> u64;
    async fn sleep(&self, ms: u32) -> Result<()>;
    fn open(&self) -> Result<Info> {
        Err("no surface".into())
    }
    fn close(&self) {}
    fn begin(&self, _: u32) -> Result<()> {
        Err("no surface".into())
    }
    /// Optional preview diagnostics. No device ABI operation or allocation.
    fn frame_plan(&self, _commands: Option<usize>, _fallback: Option<&'static str>) {}
    fn draw(&self, _: Draw) -> Result<()> {
        Err("no surface".into())
    }
    fn text(&self, _: i32, _: i32, _: &str, _: i32, _: u32) -> Result<()> {
        Err("no surface".into())
    }
    /// Optional, stable, conservative pixel bounds [left, top, right, bottom)
    /// for an opaque non-rectangular command on this display lease. Return
    /// None if bounds, validation or deterministic replay cannot be guaranteed.
    /// This query must neither draw nor change the host state.
    #[cfg(feature = "scene")]
    fn scene_bounds(&self, _: &scene::Primitive) -> Option<[i32; 4]> {
        None
    }
    async fn present(&self) -> Result<bool> {
        Err("no surface".into())
    }
    /// A local registry can answer synchronously. None uses the service channel;
    /// Some(false) means the host knows the service/version is unavailable.
    #[cfg(feature = "local-capabilities")]
    fn local_supports(&self, _: &str, _: u16) -> Option<bool> {
        None
    }
    async fn request_json(&self, _: &str, _: &str) -> Result<Value> {
        Err("no service channel".into())
    }
    /// Override only when the transport can preserve a structured error.
    /// Never infer codes by parsing a message from an existing host.
    async fn request_json_detailed(
        &self,
        operation: &str,
        args: &str,
    ) -> core::result::Result<Value, ServiceFailure> {
        self.request_json(operation, args)
            .await
            .map_err(ServiceFailure::host)
    }
    async fn request_view(&self, _: &[u8]) -> Result<Vec<u8>> {
        Err("no view service".into())
    }
    async fn request_device(&self, _: crate::device_wire::Command) -> Result<device::Reply> {
        Err("no device service".into())
    }
}

#[derive(Clone, Copy)]
pub struct Info {
    pub f_width: f64,
    pub f_height: f64,
    pub f_bpp: f64,
    pub f_framebuffer_count: f64,
}

pub struct TextOptions {
    pub size: f64,
    pub color: f64,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self {
            size: 16.0,
            color: f64::from(u32::MAX),
        }
    }
}

pub struct Context<'a, H> {
    pub args: &'a Value,
    pub host: &'a H,
}

impl<'a, H: Host> Context<'a, H> {
    pub fn now_ms(&self) -> f64 {
        self.host.now_ms() as f64
    }

    pub fn print(&self, text: String) {
        self.host.print(&text);
    }

    pub fn emit(&self, value: f64) -> Result<()> {
        self.host.print(&format!("emit={}", i32_value(value)?));
        Ok(())
    }

    pub fn open(&self) -> Result<Screen<'a, H>> {
        let info = self.host.open()?;
        Ok(Screen {
            host: self.host,
            info,
            closed: Rc::new(Cell::new(false)),
            #[cfg(feature = "scene")]
            scene: Rc::default(),
        })
    }

    pub async fn sleep(&self, ms: f64) -> Result<()> {
        self.host.sleep(u32_value(ms)?).await
    }

    pub async fn request_json(&self, operation: String, args: String) -> Result<Value> {
        self.host.request_json(&operation, &args).await
    }

    pub async fn storage_exists(&self, path: String) -> Result<bool> {
        let args = serde_json::to_string(&[path]).map_err(|error| error.to_string())?;
        decode_boolean(&self.host.request_json("storage.exists", &args).await?)
    }

    pub async fn storage_read_text(&self, path: String) -> Result<String> {
        let args = serde_json::to_string(&[path]).map_err(|error| error.to_string())?;
        decode_string(&self.host.request_json("storage.read_text", &args).await?)
    }

    pub async fn storage_write_text(&self, path: String, text: String) -> Result<()> {
        let args = serde_json::to_string(&[path, text]).map_err(|error| error.to_string())?;
        self.host.request_json("storage.write_text", &args).await?;
        Ok(())
    }

    pub fn number_arg(&self, name: String, fallback: f64, lo: f64, hi: f64) -> f64 {
        self.args[&name]
            .as_f64()
            .filter(|n| n.is_finite())
            .map_or(fallback, |n| max(lo, min(hi, n)))
    }

    pub fn bool_arg(&self, name: String, fallback: bool) -> bool {
        self.args[&name].as_bool().unwrap_or(fallback)
    }

    pub fn color_arg(&self, name: String, fallback: f64) -> f64 {
        let parsed = self.args[&name]
            .as_str()
            .filter(|s| s.encode_utf16().count() == 7)
            .and_then(|s| s.strip_prefix('#'))
            .and_then(parse_hex);
        rgb(parsed.unwrap_or(fallback))
    }
}

fn parse_hex(text: &str) -> Option<f64> {
    let text = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let (sign, text) = match text.as_bytes().first() {
        Some(b'-') => (-1.0, &text[1..]),
        Some(b'+') => (1.0, &text[1..]),
        _ => (1.0, text),
    };
    let text = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    let len = text.bytes().take_while(u8::is_ascii_hexdigit).count();
    u32::from_str_radix(&text[..len], 16)
        .ok()
        .map(|n| sign * f64::from(n))
}

pub struct Screen<'a, H> {
    host: &'a H,
    info: Info,
    closed: Rc<Cell<bool>>,
    #[cfg(feature = "scene")]
    scene: Rc<Cell<Option<scene::Snapshot>>>,
}
impl<H> Clone for Screen<'_, H> {
    fn clone(&self) -> Self {
        Self {
            host: self.host,
            info: self.info,
            closed: self.closed.clone(),
            #[cfg(feature = "scene")]
            scene: self.scene.clone(),
        }
    }
}
impl<H: Host> Screen<'_, H> {
    fn live(&self) -> Result<()> {
        if self.closed.get() {
            return Err("closed display handle".into());
        }
        Ok(())
    }
    pub fn info(&self) -> Result<Info> {
        self.live()?;
        Ok(self.info)
    }
    pub fn close(&self) {
        if !self.closed.replace(true) {
            #[cfg(feature = "scene")]
            self.scene.set(None);
            self.host.close();
        }
    }
    pub fn begin(&self, color: f64) -> Result<()> {
        self.live()?;
        #[cfg(feature = "scene")]
        self.scene.set(None);
        self.host.begin(u32_value(color)?)
    }
    pub fn report_plan(&self, commands: Option<usize>, fallback: Option<&'static str>) {
        self.host.frame_plan(commands, fallback);
    }

    // The display ABI has no abort operation. An interrupted paint may have
    // modified the only surface. Release its lease and invalidate all aliases
    // before propagating the error. Never publish a partially painted frame.
    pub(super) fn paint_checked(&self, paint: impl FnOnce() -> Result<()>) -> Result<()> {
        paint().inspect_err(|_| self.close())
    }

    pub fn paint_frame(
        &self,
        clear: f64,
        commands: Option<usize>,
        fallback: &'static str,
        paint: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        self.begin(clear)?;
        self.report_plan(commands, Some(fallback));
        self.paint_checked(paint)
    }

    pub async fn present(&self) -> Result<bool> {
        self.live()?;
        self.host.present().await
    }
    fn draw(&self, operation: i32, positions: &[f64], color: f64) -> Result<()> {
        self.live()?;
        let mut coordinates = [0; 6];
        for (out, &n) in coordinates[..positions.len()].iter_mut().zip(positions) {
            *out = i32_value(n)?;
        }
        self.host.draw(Draw {
            operation,
            coordinates,
            color: u32_value(color)?,
        })
    }
    pub fn fill_rect(&self, x: f64, y: f64, w: f64, h: f64, color: f64) -> Result<()> {
        self.draw(0, &[x, y, w, h], color)
    }
    pub fn rect(&self, x: f64, y: f64, w: f64, h: f64, color: f64) -> Result<()> {
        self.draw(1, &[x, y, w, h], color)
    }
    pub fn line(&self, x0: f64, y0: f64, x1: f64, y1: f64, color: f64) -> Result<()> {
        self.draw(2, &[x0, y0, x1, y1], color)
    }
    #[allow(clippy::too_many_arguments)]
    pub fn waveform(
        &self,
        x: f64,
        center: f64,
        step: f64,
        limit: f64,
        samples: Array<f64>,
        cursor: f64,
        scale: f64,
        color: f64,
    ) -> Result<()> {
        use super::abi::WAVE_POINTS;
        self.live()?;
        let x = i32_value(x)?;
        let step = i32_value(step)?;
        let center = i32_value(center)?;
        let limit = i32_value(limit)?;
        let color = u32_value(color)?;
        let cursor = u32_value(cursor)? as usize;
        let samples = samples.borrow_slice();
        let n = samples.len();
        if !(2..=4096).contains(&n)
            || cursor >= n
            || !scale.is_finite()
            || limit < 0
            || i16::try_from(step).is_err()
            || i16::try_from(x).is_err()
            || i16::try_from(x + (n as i32 - 1) * step).is_err()
            || i16::try_from(i64::from(center) - i64::from(limit)).is_err()
            || i16::try_from(i64::from(center) + i64::from(limit)).is_err()
            || samples.iter().any(|v| !v.is_finite())
        {
            return Err("invalid waveform geometry or samples".into());
        }
        let mut ys = [0i16; WAVE_POINTS];
        let mut len = 0;
        let mut start = x;
        for &sample in samples[cursor..].iter().chain(&samples[..cursor]) {
            let scaled = (sample * scale).clamp(-f64::from(limit), f64::from(limit));
            ys[len] = (center - floor(scaled) as i32) as i16;
            len += 1;
            if len == WAVE_POINTS {
                self.host
                    .draw(Draw::waveform(start as i16, step as i16, &ys, color).unwrap())?;
                start += step * (WAVE_POINTS as i32 - 1);
                ys[0] = ys[len - 1];
                len = 1;
            }
        }
        if len > 1 {
            self.host
                .draw(Draw::waveform(start as i16, step as i16, &ys[..len], color).unwrap())?;
        }
        Ok(())
    }
    pub fn fill_circle(&self, x: f64, y: f64, r: f64, color: f64) -> Result<()> {
        self.draw(3, &[x, y, r], color)
    }
    pub fn circle(&self, x: f64, y: f64, r: f64, color: f64) -> Result<()> {
        self.draw(4, &[x, y, r], color)
    }
    pub fn fill_round_rect(
        &self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        r: f64,
        color: f64,
    ) -> Result<()> {
        self.draw(6, &[x, y, w, h, r], color)
    }
    pub fn round_rect(&self, x: f64, y: f64, w: f64, h: f64, r: f64, color: f64) -> Result<()> {
        self.draw(7, &[x, y, w, h, r], color)
    }
    pub fn fill_triangle(&self, positions: [f64; 6], color: f64) -> Result<()> {
        self.draw(8, &positions, color)
    }
    pub fn text(&self, x: f64, y: f64, text: String, opts: TextOptions) -> Result<()> {
        self.text_ref(x, y, &text, opts)
    }
    pub fn text_ref(&self, x: f64, y: f64, text: &str, opts: TextOptions) -> Result<()> {
        self.live()?;
        self.host.text(
            i32_value(x)?,
            i32_value(y)?,
            text,
            i32_value(opts.size)?,
            u32_value(opts.color)?,
        )
    }
}

fn to_uint32(value: f64) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    let integer = if value < 0.0 {
        -floor(-value)
    } else {
        floor(value)
    };
    libm::fmod(integer, 4_294_967_296.0) as i64 as u32
}

#[test]
fn uint32_truncates_before_wrapping() {
    for (input, expected) in [
        (-0.9, 0),
        (-1.9, u32::MAX),
        (4_294_967_297.5, 1),
        (-4_294_967_297.5, u32::MAX),
        (f64::NAN, 0),
        (f64::INFINITY, 0),
    ] {
        assert_eq!(to_uint32(input), expected);
    }
}

pub fn rgb(value: f64) -> f64 {
    f64::from(0xff00_0000 | (to_uint32(value) & 0xff_ffff))
}
pub fn floor(n: f64) -> f64 {
    libm::floor(n)
}
#[inline]
pub fn floor_div(value: f64, divisor: u32) -> f64 {
    NonZeroU32::new(divisor)
        .and_then(|divisor| integer_floor_div(value, divisor))
        .unwrap_or_else(|| floor(value / f64::from(divisor)))
}
pub fn abs(n: f64) -> f64 {
    n.abs()
}
pub fn min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b && b.is_sign_negative() {
        b
    } else {
        a.min(b)
    }
}
pub fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == b && b.is_sign_positive() {
        b
    } else {
        a.max(b)
    }
}
pub fn truth_number(n: f64) -> bool {
    n != 0.0 && !n.is_nan()
}

pub trait StringValue {
    fn into_js_string(self) -> String;
    fn append_to(self, output: &mut String)
    where
        Self: Sized,
    {
        output.push_str(&self.into_js_string());
    }
}
impl StringValue for String {
    fn into_js_string(self) -> String {
        self
    }
}
impl StringValue for bool {
    fn append_to(self, output: &mut String) {
        output.push_str(if self { "true" } else { "false" });
    }
    fn into_js_string(self) -> String {
        self.to_string()
    }
}
impl StringValue for f64 {
    fn append_to(self, output: &mut String) {
        output.push_str(dragonbox_ecma::Buffer::new().format(self));
    }
    fn into_js_string(self) -> String {
        // Use ECMAScript exponent thresholds and tie-breaking for both
        // interpolation and JSON. Rust Display can round the last digit up.
        dragonbox_ecma::Buffer::new().format(self).into()
    }
}
pub fn string(value: impl StringValue) -> String {
    value.into_js_string()
}
pub fn join(a: impl StringValue, b: impl StringValue) -> String {
    let mut text = string(a);
    b.append_to(&mut text);
    text
}
pub fn concat<const N: usize>(parts: [String; N]) -> String {
    parts.concat()
}

pub struct Finally<F: FnOnce()>(Option<F>);
impl<F: FnOnce()> Finally<F> {
    pub fn new(f: F) -> Self {
        Self(Some(f))
    }
}
impl<F: FnOnce()> Drop for Finally<F> {
    fn drop(&mut self) {
        if let Some(cleanup) = self.0.take() {
            cleanup();
        }
    }
}

#[derive(Clone)]
pub struct Random(Rc<Cell<u32>>);
impl Random {
    pub fn new(seed: f64) -> Self {
        let state = to_uint32(seed);
        Self(Rc::new(Cell::new(if state == 0 { 1 } else { state })))
    }

    pub fn int(&self, lo: f64, hi: f64) -> f64 {
        let mut x = self.0.get();
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0.set(x);
        floor((f64::from(x) / 4_294_967_296.0) * (hi - lo + 1.0)) + lo
    }
}

#[derive(Clone)]
pub struct Array<T>(Rc<RefCell<Vec<T>>>);
impl<T: Clone> Default for Array<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T: Clone> Array<T> {
    pub fn new() -> Self {
        Self(Rc::new(RefCell::new(Vec::new())))
    }
    pub fn from_vec(values: Vec<T>) -> Self {
        Self(Rc::new(RefCell::new(values)))
    }

    pub fn into_vec(self) -> Vec<T> {
        // Fresh JSX trees are unique. Snapshot only when TS still holds an alias.
        match Rc::try_unwrap(self.0) {
            Ok(values) => values.into_inner(),
            Err(shared) => shared.borrow().clone(),
        }
    }

    pub fn borrow_slice(&self) -> Ref<'_, [T]> {
        Ref::map(self.0.borrow(), Vec::as_slice)
    }

    pub fn from_length(length: f64, mapper: impl Fn(f64) -> Result<T>) -> Result<Self> {
        // Array.from truncates fractions and treats NaN and negatives as zero.
        // The unsigned cast does that after excluding invalid JS array lengths.
        if length >= 4_294_967_296.0 {
            return Err("array length overflow".into());
        }
        let len = length as usize;
        let mut values = Vec::new();
        values
            .try_reserve_exact(len)
            .map_err(|_| "array too large")?;
        for index in 0..len {
            values.push(mapper(index as f64)?);
        }
        Ok(Self::from_vec(values))
    }

    pub fn iter(&self) -> impl Iterator<Item = T> + use<T> {
        let array = self.clone();
        let mut index = 0;
        core::iter::from_fn(move || {
            let value = array.0.borrow().get(index).cloned();
            index += 1;
            value
        })
    }

    pub fn length(&self) -> f64 {
        self.0.borrow().len() as f64
    }
    pub fn push(&self, value: T) -> f64 {
        let mut values = self.0.borrow_mut();
        values.push(value);
        values.len() as f64
    }

    pub fn extend(&self, other: Self) {
        if !Rc::ptr_eq(&self.0, &other.0) {
            self.0.borrow_mut().extend_from_slice(&other.0.borrow());
        } else {
            let copy = other.0.borrow().clone();
            self.0.borrow_mut().extend(copy);
        }
    }

    pub fn slice(&self, start: f64, end: f64) -> Self {
        let values = self.0.borrow();
        let bound = |n: f64| {
            let index = n as isize;
            if index < 0 {
                values.len().saturating_sub(index.unsigned_abs())
            } else {
                (index as usize).min(values.len())
            }
        };
        let start = bound(start);
        Self::from_vec(values[start..bound(end).max(start)].to_vec())
    }

    // Callback methods snapshot the length, not the contents. Read each
    // element just before the call and never borrow across user code.
    fn entries(&self) -> impl Iterator<Item = (f64, T)> + use<T> {
        let count = self.0.borrow().len();
        self.iter()
            .take(count)
            .enumerate()
            .map(|(i, value)| (i as f64, value))
    }

    pub fn map<U: Clone>(&self, f: impl Fn(T, f64) -> Result<U>) -> Result<Array<U>> {
        self.entries()
            .map(|(i, value)| f(value, i))
            .collect::<Result<Vec<_>>>()
            .map(Array::from_vec)
    }

    pub fn for_each(&self, f: impl Fn(T, f64) -> Result<()>) -> Result<()> {
        self.entries().try_for_each(|(i, value)| f(value, i))
    }

    pub fn filter(&self, f: impl Fn(T, f64) -> Result<bool>) -> Result<Self> {
        let mut kept = Vec::new();
        for (i, value) in self.entries() {
            if f(value.clone(), i)? {
                kept.push(value);
            }
        }
        Ok(Self::from_vec(kept))
    }

    pub fn find(&self, f: impl Fn(T, f64) -> Result<bool>) -> Result<Option<T>> {
        for (i, value) in self.entries() {
            if f(value.clone(), i)? {
                return Ok(Some(value));
            }
        }
        Ok(None)
    }

    pub fn find_index(&self, f: impl Fn(T, f64) -> Result<bool>) -> Result<f64> {
        for (i, value) in self.entries() {
            if f(value, i)? {
                return Ok(i);
            }
        }
        Ok(-1.0)
    }

    pub fn sort(&self, compare: impl Fn(T, T) -> Result<f64>) -> Result<Self> {
        let mut values = self.0.borrow().clone();
        // Stable insertion sort suits the small arrays accepted by this prototype.
        for i in 1..values.len() {
            let mut j = i;
            while j > 0 && compare(values[j].clone(), values[j - 1].clone())? < 0.0 {
                values.swap(j, j - 1);
                j -= 1;
            }
        }
        // Comparators can append to the same array. Only the original prefix
        // was sorted; do not replace the tail or borrow across a callback.
        self.0.borrow_mut()[..values.len()].swap_with_slice(&mut values);
        Ok(self.clone())
    }

    pub fn with_capacity(capacity: u32) -> Result<Self> {
        let mut values = Vec::new();
        values
            .try_reserve_exact(capacity as usize)
            .map_err(|_| "array capacity too large")?;
        Ok(Self::from_vec(values))
    }
}
impl Array<f32> {
    pub fn len_u32(&self) -> u32 {
        self.0.borrow().len() as u32
    }

    pub fn get_u32(&self, index: u32) -> Result<f32> {
        self.0
            .borrow()
            .get(index as usize)
            .copied()
            .ok_or_else(|| invalid_f32_index(index))
    }

    pub fn set_u32(&self, index: u32, value: f32) -> Result<()> {
        let mut values = self.0.borrow_mut();
        let slot = values
            .get_mut(index as usize)
            .ok_or_else(|| invalid_f32_index(index))?;
        *slot = value;
        Ok(())
    }

    pub fn push_f32(&self, value: f32) -> Result<()> {
        let mut values = self.0.borrow_mut();
        values.try_reserve(1).map_err(|_| "f32 buffer too large")?;
        values.push(value);
        Ok(())
    }
}

#[cold]
fn invalid_f32_index(index: u32) -> String {
    index_error("invalid f32 buffer index ", f64::from(index))
}

// Keep alloc::fmt::format_inner (and its unwind personality in some
// prebuilt liballocs) out of abort-only C archives. One allocation, and
// the same number spelling as TS interpolation, including NaN and -0.
#[cold]
fn index_error(prefix: &str, index: f64) -> String {
    let mut buffer = dragonbox_ecma::Buffer::new();
    let digits = buffer.format(index);
    let mut message = String::with_capacity(prefix.len() + digits.len());
    message.push_str(prefix);
    message.push_str(digits);
    message
}

pub fn get_at<T: Clone>(array: &Array<T>, index: f64) -> Option<T> {
    u32_value(index).ok().and_then(|i| get_at_index(array, i))
}

// A proven nonnegative integer still needs a fresh array bounds check.
pub fn get_at_index<T: Clone>(array: &Array<T>, index: u32) -> Option<T> {
    array.0.borrow().get(index as usize).cloned()
}

pub fn at_index<T: Clone>(array: &Array<T>, index: u32) -> Result<T> {
    get_at_index(array, index).ok_or_else(|| index_error("invalid array index ", f64::from(index)))
}

pub fn at<T: Clone>(array: &Array<T>, index: f64) -> Result<T> {
    get_at(array, index).ok_or_else(|| index_error("invalid array index ", index))
}

pub fn set_at<T>(array: &Array<T>, index: f64, value: T) -> Result<()> {
    let mut values = array.0.borrow_mut();
    let slot = u32_value(index)
        .ok()
        .and_then(|i| values.get_mut(i as usize));
    *slot.ok_or_else(|| index_error("invalid array index ", index))? = value;
    Ok(())
}

#[derive(Clone)]
pub struct Set<T>(Rc<RefCell<BTreeSet<T>>>);
impl<T: Ord + Clone> Default for Set<T> {
    fn default() -> Self {
        Self::new()
    }
}
impl<T: Ord + Clone> Set<T> {
    pub fn new() -> Self {
        Self(Rc::new(RefCell::new(BTreeSet::new())))
    }
    pub fn from_array(array: Array<T>) -> Self {
        Self(Rc::new(RefCell::new(array.iter().collect())))
    }
    pub fn has(&self, value: T) -> bool {
        self.0.borrow().contains(&value)
    }
    pub fn size(&self) -> f64 {
        self.0.borrow().len() as f64
    }
    pub fn delete(&self, value: T) -> bool {
        self.0.borrow_mut().remove(&value)
    }
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
    pub fn add(&self, value: T) -> Self {
        self.0.borrow_mut().insert(value);
        self.clone()
    }
}

/// Scalar map. Clones share mutations, and no borrow escapes a call.
#[derive(Clone, Default)]
pub struct Map<K, V>(Rc<RefCell<BTreeMap<K, V>>>);
impl<K: Ord + Clone, V: Clone> Map<K, V> {
    pub fn new() -> Self {
        Self(Rc::new(RefCell::new(BTreeMap::new())))
    }
    pub fn get(&self, key: K) -> Option<V> {
        self.0.borrow().get(&key).cloned()
    }
    pub fn has(&self, key: K) -> bool {
        self.0.borrow().contains_key(&key)
    }
    pub fn set(&self, key: K, value: V) -> Self {
        self.0.borrow_mut().insert(key, value);
        self.clone()
    }
    pub fn size(&self) -> f64 {
        self.0.borrow().len() as f64
    }
    pub fn delete(&self, key: K) -> bool {
        self.0.borrow_mut().remove(&key).is_some()
    }
    pub fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

/// SameValueZero for membership only. Do not use these keys to implement
/// insertion-order iteration, or for Object.is-style reactive equality.
pub fn set_number_key(value: f64) -> u64 {
    if value == 0.0 {
        0
    } else if value.is_nan() {
        f64::NAN.to_bits()
    } else {
        value.to_bits()
    }
}
impl Set<u64> {
    pub fn from_numbers(array: Array<f64>) -> Self {
        Self(Rc::new(RefCell::new(
            array.iter().map(set_number_key).collect(),
        )))
    }
}

pub fn json_numbers(out: &mut String, values: Array<f64>) {
    out.push('[');
    for (i, &v) in values.0.borrow().iter().enumerate() {
        if i != 0 {
            out.push(',');
        }
        out.push_str(&json_number(v));
    }
    out.push(']');
}

pub fn json_number(value: f64) -> String {
    if value.is_finite() {
        string(value)
    } else {
        String::from("null")
    }
}

pub fn json_string(value: String) -> String {
    serde_json::to_string(&value).expect("strings always serialize to JSON")
}

pub fn json_parse(text: String) -> Result<Value> {
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

pub fn parse_json_number(text: String, fallback: f64) -> f64 {
    serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|value| value.as_f64())
        .unwrap_or(fallback)
}

pub fn decode_number(value: &Value) -> Result<f64> {
    value
        .as_f64()
        .ok_or_else(|| "expected a JSON number".into())
}

pub fn decode_string(value: &Value) -> Result<String> {
    value
        .as_str()
        .map(String::from)
        .ok_or_else(|| "expected a JSON string".into())
}

pub fn decode_boolean(value: &Value) -> Result<bool> {
    value
        .as_bool()
        .ok_or_else(|| "expected a JSON boolean".into())
}

pub fn decode_array<T: Clone>(
    value: &Value,
    decode: impl Fn(&Value) -> Result<T>,
) -> Result<Array<T>> {
    let values = value.as_array().ok_or("expected a JSON array")?;
    values
        .iter()
        .map(decode)
        .collect::<Result<Vec<_>>>()
        .map(Array::from_vec)
}
