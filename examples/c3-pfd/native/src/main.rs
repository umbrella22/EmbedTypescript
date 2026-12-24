//! Serial host gate. Output rows describe transfer areas in native flush order.
use pfd_native::{
    damage::Damage,
    native::{render, Geometry},
    paint::{self, Frame},
};
use rs_lvgl::{sys as lv, ColorFormat, DisplayBuffers, DisplayBuilder, PixelBuffer};
use std::{cell::RefCell, rc::Rc, time::Instant};
fn main() {
    let cache = Geometry::default();
    let frame = Rc::new(RefCell::new(Frame::default()));
    let mut next = Frame::default();
    let mut expected = Frame::default();
    let shadow = Rc::new(RefCell::new(vec![0; 240 * 320 * 2]));
    let areas = Rc::new(RefCell::new(Vec::with_capacity(20)));
    let (s, a) = (shadow.clone(), areas.clone());
    // SAFETY: single UI thread with a live allocator and no external display.
    let rt = unsafe { rs_lvgl::Lvgl::init() }.unwrap();
    let output = frame.clone();
    let display = DisplayBuilder::new(240, 320)
        .color_format(ColorFormat::Rgb565)
        .buffers(DisplayBuffers::Single(PixelBuffer::Owned(
            vec![0; 7680].into_boxed_slice(),
        )))
        .build(move |flush| {
            // SAFETY: consume every borrowed row before returning from flush.
            let (r, rows) = output
                .borrow()
                .transfer(flush.area, unsafe { flush.rows() });
            a.borrow_mut()
                .push((r.x1, r.y1, r.x2 - r.x1 + 1, r.y2 - r.y1 + 1));
            let mut p = s.borrow_mut();
            for (j, row) in rows.enumerate() {
                let start = ((r.y1 as usize + j) * 240 + r.x1 as usize) * 2;
                p[start..start + row.len()].copy_from_slice(row);
            }
        })
        .unwrap();
    let disp = display.raw().as_ptr();
    // SAFETY: single active display. The hook is removed before frame drop.
    let screen = unsafe { lv::lv_display_get_screen_active(disp) };
    let hook = unsafe {
        lv::lv_obj_add_event_cb(
            screen,
            Some(paint::paint),
            lv::lv_event_code_t_LV_EVENT_DRAW_MAIN,
            Rc::as_ptr(&frame).cast_mut().cast(),
        )
    };
    assert!(!hook.is_null());
    for mode in 0..3 {
        for k in 0..6 {
            for i in 0..48 {
                next.reset();
                let start = Instant::now();
                render(&mut next, k, i, Some(&cache));
                let prep = start.elapsed().as_nanos();
                expected.reset();
                render(&mut expected, k, i, None);
                assert!(expected.same_commands(&next));
                areas.borrow_mut().clear();
                let start = Instant::now();
                let damage = Damage::prepare(&frame.borrow(), &mut next, mode, i == 0 || k == 5);
                // SAFETY: screen and display stay live and the previous flush is drained.
                unsafe {
                    if let Some(damage) = damage {
                        for rect in damage.areas() {
                            lv::lv_obj_invalidate_area(screen, &paint::area(rect));
                        }
                    } else {
                        lv::lv_obj_invalidate(screen);
                    }
                    std::mem::swap(&mut *frame.borrow_mut(), &mut next);
                    lv::lv_refr_now(disp);
                }
                let draw = start.elapsed().as_nanos();
                let incremental = shadow.borrow().clone();
                print!("STEP {mode} {k} {i} {prep} {draw}");
                for (x, y, w, h) in areas.borrow().iter() {
                    print!(" {x},{y},{w},{h}");
                }
                println!();
                println!("VISITS {mode} {k} {i} {}", frame.borrow().visits());
                frame.borrow_mut().clear_index();
                // SAFETY: force a complete reference through the same live display.
                unsafe {
                    lv::lv_obj_invalidate(screen);
                    lv::lv_refr_now(disp);
                }
                let full = shadow.borrow();
                if let Some(p) = full.iter().zip(&incremental).position(|(a, b)| a != b) {
                    panic!(
                        "damage mode={mode} k={k} i={i} pixel {},{}",
                        p / 2 % 240,
                        p / 480
                    )
                }
                if let Some(dir) = std::env::var_os("PFD_REFERENCE") {
                    assert!(
                        std::fs::read(std::path::Path::new(&dir).join(format!("ref-{k}-{i}")))
                            .unwrap()
                            == *full,
                        "original {k} {i}"
                    );
                }
            }
        }
    }
    // SAFETY: the only callback user and synchronous display have quiesced.
    unsafe {
        assert!(lv::lv_obj_remove_event_dsc(screen, hook));
        display.delete();
        rt.shutdown();
    }
}
