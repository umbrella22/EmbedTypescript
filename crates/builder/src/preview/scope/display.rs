//! The only LVGL owner. Socket readers and the application process never see
//! native handles. A completed full-buffer flush is the desktop display fence.
use super::super::touch::Contact;
use crate::Result;
use embedts_ui_rslvgl::{wire, Adapter};
use escope_lvgl::TreeSource;
use escope_protocol::{InputTap, Status, UiNode};
use rs_lvgl_sys as lv;
use std::{
    cell::Cell,
    ptr::{self, NonNull},
    rc::Rc,
    time::Instant,
};

unsafe extern "C" fn flush(d: *mut lv::lv_display_t, _: *const lv::lv_area_t, _: *mut u8) {
    // SAFETY: the flag lives through display deletion. Single synchronous buffer.
    unsafe {
        (*lv::lv_display_get_user_data(d).cast::<Cell<bool>>()).set(true);
        lv::lv_display_flush_ready(d);
    }
}

unsafe extern "C" fn pointer(i: *mut lv::lv_indev_t, data: *mut lv::lv_indev_data_t) {
    // SAFETY: event mode; tap() installs a sample for each synchronous read.
    unsafe {
        let sample = lv::lv_indev_get_user_data(i).cast::<lv::lv_indev_data_t>();
        if !sample.is_null() {
            (*data).point = (*sample).point;
            (*data).state = (*sample).state;
        }
    }
}

pub(super) struct Display {
    display: NonNull<lv::lv_display_t>,
    input: NonNull<lv::lv_indev_t>,
    adapter: Adapter,
    draw: Vec<u32>,
    flushed: Rc<Cell<bool>>,
    pub size: [u16; 2],
    pub pixels: Vec<u8>,
    pub mounted: bool,
    pub revision: u32,
    pub frame: u64,
    pub frame_ms: Option<u32>,
    last_frame: Option<Instant>,
    last_tick: Instant,
    pub canvas: bool,
    pub interactive: bool,
    touch: Contact,
    release: Option<Instant>,
    touch_pending: bool,
    epoch: Instant,
}

impl Display {
    // SAFETY: caller owns the process-wide LVGL instance for the entire lifetime.
    pub unsafe fn new([w, h]: [u16; 2]) -> Self {
        unsafe {
            lv::lv_init();
            let display =
                NonNull::new(lv::lv_display_create(w.into(), h.into())).expect("LVGL display");
            let d = display.as_ptr();
            let format = lv::lv_color_format_t_LV_COLOR_FORMAT_RGB565;
            lv::lv_display_set_color_format(d, format);
            let stride = lv::lv_draw_buf_width_to_stride(w.into(), format);
            let bytes = stride * u32::from(h);
            const {
                assert!(lv::LV_DRAW_BUF_ALIGN <= 4);
            }
            let mut draw = vec![0u32; bytes.div_ceil(4) as usize];
            let flushed = Rc::new(Cell::new(false));
            lv::lv_display_set_user_data(d, Rc::as_ptr(&flushed).cast_mut().cast());
            lv::lv_display_set_buffers(
                d,
                draw.as_mut_ptr().cast(),
                ptr::null_mut(),
                bytes,
                lv::lv_display_render_mode_t_LV_DISPLAY_RENDER_MODE_FULL,
            );
            lv::lv_display_set_flush_cb(d, Some(flush));
            let theme = lv::lv_theme_default_init(
                d,
                lv::lv_palette_main(lv::lv_palette_t_LV_PALETTE_BLUE),
                lv::lv_palette_main(lv::lv_palette_t_LV_PALETTE_RED),
                true,
                &raw const lv::lv_font_montserrat_16,
            );
            lv::lv_display_set_theme(d, theme);
            let root = NonNull::new(lv::lv_display_get_screen_active(d)).expect("LVGL screen");
            lv::lv_obj_set_style_bg_color(root.as_ptr(), lv::lv_color_make(16, 32, 44), 0);
            let adapter = Adapter::new(root)
                .with_budget(wire::WIDGETS_MAX)
                .with_fonts([
                    &raw const lv::lv_font_montserrat_16,
                    &raw const lv::lv_font_montserrat_28,
                    &raw const lv::lv_font_montserrat_48,
                ]);
            let input = NonNull::new(lv::lv_indev_create()).expect("LVGL input");
            lv::lv_indev_set_type(input.as_ptr(), lv::lv_indev_type_t_LV_INDEV_TYPE_POINTER);
            lv::lv_indev_set_display(input.as_ptr(), d);
            lv::lv_indev_set_mode(input.as_ptr(), lv::lv_indev_mode_t_LV_INDEV_MODE_EVENT);
            lv::lv_indev_set_read_cb(input.as_ptr(), Some(pointer));
            Self {
                display,
                input,
                adapter,
                draw,
                flushed,
                size: [w, h],
                pixels: vec![0; usize::from(w) * usize::from(h) * 2],
                mounted: false,
                canvas: false,
                interactive: false,
                touch: Contact::default(),
                release: None,
                touch_pending: false,
                epoch: Instant::now(),
                revision: 1,
                frame: 1,
                last_frame: None,
                frame_ms: None,
                last_tick: Instant::now(),
            }
        }
    }

    fn publish(&mut self) {
        let now = Instant::now();
        self.frame += 1;
        self.frame_ms = self
            .last_frame
            .replace(now)
            .map(|t| (now - t).as_millis().min(u32::MAX as u128) as u32);
    }

    pub fn close_canvas(&mut self) {
        self.touch = Contact::default();
        self.touch_pending = false;
        self.release = None;
        self.interactive = false;
        self.epoch = Instant::now();
    }
    pub fn input(&self) -> bool {
        self.mounted || (self.canvas && self.interactive)
    }
    pub fn contact(&mut self, started: Instant, expired: bool) -> Option<Vec<u8>> {
        if !expired && !self.touch_pending {
            return None;
        }
        self.touch_pending = false;
        let elapsed = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
        Some(
            std::iter::once(elapsed)
                .chain(self.touch.words)
                .flat_map(u32::to_le_bytes)
                .collect(),
        )
    }
    pub fn advance(&mut self, force: bool) {
        // The display owner completes a pending tap even if the client leaves.
        if let Some(end) = self.release.filter(|t| Instant::now() >= *t) {
            self.release = None;
            self.touch
                .update([end.duration_since(self.epoch).as_millis() as u32, 0, 0, 0]);
            self.touch_pending = true;
        }
        let ms = self.last_tick.elapsed().as_millis();
        if ms < 8 && !force {
            return;
        }
        // SAFETY: no app or TCP worker calls LVGL. The draw buffer is only read
        // after the synchronous software renderer has finished using it.
        unsafe {
            self.last_tick += std::time::Duration::from_millis(ms as u64);
            lv::lv_tick_inc(ms as u32);
            lv::lv_timer_handler();
            if force {
                lv::lv_refr_now(self.display.as_ptr());
            }
            if self.flushed.replace(false) && self.mounted {
                let stride = (*lv::lv_display_get_buf_active(self.display.as_ptr()))
                    .header
                    .stride() as usize;
                let draw = std::slice::from_raw_parts(
                    self.draw.as_ptr().cast::<u8>(),
                    self.draw.len() * 4,
                );
                let width = usize::from(self.size[0]) * 2;
                for (dst, src) in self
                    .pixels
                    .chunks_exact_mut(width)
                    .zip(draw.chunks_exact(stride))
                {
                    dst.copy_from_slice(&src[..width]);
                    #[cfg(target_endian = "big")]
                    for pixel in dst.chunks_exact_mut(2) {
                        pixel.swap(0, 1);
                    }
                }
                self.publish();
            }
        }
    }

    pub fn reset(&mut self) {
        self.adapter.release();
        self.close_canvas();
        self.mounted = false;
        self.canvas = false;
        self.revision = self.revision.wrapping_add(1).max(1);
        self.pixels.fill(0);
        self.publish();
        self.last_frame = None;
        self.frame_ms = None;
    }

    pub fn view(&mut self, bytes: &[u8]) -> Result<Vec<u8>> {
        let reply = self.adapter.request(bytes)?;
        match bytes[0] {
            wire::UNMOUNT => self.reset(),
            wire::MOUNT | wire::RENDER => {
                self.mounted = true;
                self.canvas = false;
                self.revision = self.revision.wrapping_add(1).max(1);
                self.advance(true);
            }
            _ => {}
        }
        Ok(reply)
    }

    pub fn patch(&mut self, packet: &[u8]) -> Result<()> {
        let (header, data) = packet.split_at_checked(8).ok_or("missing damage header")?;
        let [x, y, r, b] =
            [0, 2, 4, 6].map(|i| usize::from(u16::from_le_bytes([header[i], header[i + 1]])));
        let [w, h] = self.size.map(usize::from);
        if self.mounted || x >= r || y >= b || r > w || b > h || data.len() != (r - x) * (b - y) * 2
        {
            return Err("invalid Canvas damage".into());
        }
        if !self.canvas {
            if [x, y, r, b] != [0, 0, w, h] {
                return Err("missing initial full frame".into());
            }
            self.canvas = true;
            self.revision = self.revision.wrapping_add(1).max(1);
        }
        for (dst, src) in self
            .pixels
            .chunks_exact_mut(w * 2)
            .skip(y)
            .zip(data.chunks_exact((r - x) * 2))
        {
            dst[x * 2..r * 2].copy_from_slice(src);
        }
        self.publish();
        Ok(())
    }

    pub fn tap(&mut self, tap: InputTap) -> std::result::Result<(), Status> {
        if !self.input() {
            return Err(Status::Unsupported);
        }
        if tap.x >= self.size[0].into()
            || tap.y >= self.size[1].into()
            || !(1..=5000).contains(&tap.hold_ms)
        {
            return Err(Status::InvalidArgument);
        }
        if self.canvas {
            if self.release.is_some() {
                return Err(Status::Busy);
            }
            let now = Instant::now();
            self.touch.update([
                now.duration_since(self.epoch).as_millis() as u32,
                tap.x,
                tap.y,
                1,
            ]);
            self.release = Some(now + std::time::Duration::from_millis(tap.hold_ms.into()));
            self.touch_pending = true;
            return Ok(());
        }
        // SAFETY: both samples are consumed before this stack slot expires.
        // No outstanding down state can survive a disconnect or hot restart.
        unsafe {
            let i = self.input.as_ptr();
            let mut sample = lv::lv_indev_data_t::default();
            sample.point.x = tap.x as i32;
            sample.point.y = tap.y as i32;
            for state in [
                lv::lv_indev_state_t_LV_INDEV_STATE_PRESSED,
                lv::lv_indev_state_t_LV_INDEV_STATE_RELEASED,
            ] {
                if state == lv::lv_indev_state_t_LV_INDEV_STATE_RELEASED {
                    lv::lv_tick_inc(tap.hold_ms);
                }
                sample.state = state;
                lv::lv_indev_set_user_data(i, ptr::from_mut(&mut sample).cast());
                lv::lv_indev_read(i);
            }
            lv::lv_indev_set_user_data(i, ptr::null_mut());
        }
        self.revision = self.revision.wrapping_add(1).max(1);
        self.advance(true);
        Ok(())
    }

    pub fn node(&mut self, cursor: u32) -> std::result::Result<UiNode<'_>, Status> {
        if self.mounted {
            let mut node = self.adapter.read_node(cursor)?;
            node.revision = self.revision;
            // Bound a single CBOR node while preserving UTF-8 boundaries.
            node.name = &node.name[..node.name.floor_char_boundary(768)];
            return Ok(node);
        }
        if cursor != 0 {
            return Err(Status::InvalidArgument);
        }
        Ok(UiNode {
            revision: self.revision,
            id: 1,
            parent: 0,
            kind: if self.canvas { "canvas" } else { "screen" },
            name: "EmbedTS",
            x: 0,
            y: 0,
            width: self.size[0].into(),
            height: self.size[1].into(),
            flags: 0,
            next_cursor: None,
        })
    }
}

impl Drop for Display {
    fn drop(&mut self) {
        self.adapter.release();
        // SAFETY: delete callbacks before dropping their retained allocations.
        unsafe {
            lv::lv_indev_delete(self.input.as_ptr());
            lv::lv_display_delete(self.display.as_ptr());
            lv::lv_deinit();
        }
    }
}
