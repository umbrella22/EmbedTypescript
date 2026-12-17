//! Exercise real RGB565 PARTIAL flushes, not the inspector's FULL framebuffer.
use embedts_device::view_wire::{self as wire, Appearance, Canvas, Change, Kind, Rect, WidgetSpec};
use embedts_ui_rslvgl::Adapter;
use rs_lvgl_sys as lv;
use std::{
    cell::RefCell,
    ptr::{self, NonNull},
    rc::Rc,
};

const W: usize = 101;
const H: usize = 77;
struct Shadow {
    pixels: Vec<u16>,
    regions: Vec<[i32; 4]>,
}
unsafe extern "C" fn flush(d: *mut lv::lv_display_t, area: *const lv::lv_area_t, pixels: *mut u8) {
    // SAFETY: the test owns the display and its backing storage on this thread.
    unsafe {
        let a = *area;
        let mut s = (*lv::lv_display_get_user_data(d).cast::<RefCell<Shadow>>()).borrow_mut();
        let stride = (*lv::lv_display_get_buf_active(d)).header.stride() as usize;
        s.regions.push([a.x1, a.y1, a.x2, a.y2]);
        for y in a.y1..=a.y2 {
            let row = pixels.add((y - a.y1) as usize * stride);
            for x in a.x1..=a.x2 {
                s.pixels[y as usize * W + x as usize] = row
                    .add((x - a.x1) as usize * 2)
                    .cast::<u16>()
                    .read_unaligned();
            }
        }
        lv::lv_display_flush_ready(d);
    }
}

fn list(x: i16, width: u16) -> Rc<Canvas> {
    Rc::new(Canvas {
        clear: 0x1122,
        rects: vec![
            Rect {
                x,
                y: 4,
                width,
                height: 9,
                rgb565: 0xf800,
            },
            Rect {
                x: 7,
                y: 7,
                width: 11,
                height: 2,
                rgb565: 0x07e0,
            },
            Rect {
                x: 42,
                y: 25,
                width: u16::MAX,
                height: u16::MAX,
                rgb565: 0x001f,
            },
        ],
    })
}
fn layer(position: [i32; 2], size: [i32; 2], canvas: Rc<Canvas>) -> WidgetSpec<'static> {
    WidgetSpec {
        position,
        size,
        canvas: Some(canvas),
        appearance: Appearance {
            kind: Kind::Canvas,
            ..Default::default()
        },
        value: 0,
        text: "",
    }
}
fn edit(index: u8, canvas: Rc<Canvas>) -> Change<'static> {
    Change {
        index,
        canvas: Some(canvas),
        value: None,
        position: None,
        size: None,
        text: None,
    }
}

#[test]
fn partial_updates_match_independent_composition_and_only_invalidate_visible_damage() {
    // Separate test executable: LVGL has process-global mutable state.
    unsafe {
        lv::lv_init();
        let d = lv::lv_display_create(W as i32, H as i32);
        let format = lv::lv_color_format_t_LV_COLOR_FORMAT_RGB565;
        lv::lv_display_set_color_format(d, format);
        let bytes = lv::lv_draw_buf_width_to_stride(W as u32, format) * H as u32;
        let mut buf = vec![0u32; bytes.div_ceil(4) as usize];
        let s = RefCell::new(Shadow {
            pixels: vec![0; W * H],
            regions: Vec::new(),
        });
        lv::lv_display_set_user_data(d, ptr::from_ref(&s).cast_mut().cast());
        lv::lv_display_set_buffers(
            d,
            buf.as_mut_ptr().cast(),
            ptr::null_mut(),
            bytes,
            lv::lv_display_render_mode_t_LV_DISPLAY_RENDER_MODE_PARTIAL,
        );
        lv::lv_display_set_flush_cb(d, Some(flush));
        let root = NonNull::new(lv::lv_display_get_screen_active(d)).unwrap();
        lv::lv_obj_set_style_bg_color(root.as_ptr(), lv::lv_color_make(0, 0, 0), 0);
        let mut adapter = Adapter::new(root);
        let front = Rc::new(Canvas {
            clear: 0xffe0,
            rects: Vec::new(),
        });
        let mount = wire::encode_mount(
            [
                layer([11, 13], [47, 29], list(-3, 9)),
                layer([22, 15], [4, 20], front.clone()),
                WidgetSpec {
                    position: [0, 0],
                    size: [1, 1],
                    canvas: None,
                    appearance: Appearance::default(),
                    text: "",
                    value: 0,
                },
            ]
            .into_iter(),
        )
        .unwrap();
        let check = |ox: i32, oy: i32, w: i32, h: i32, x: i32, width: i32| {
            lv::lv_refr_now(d);
            let mut shadow = s.borrow_mut();
            for (i, &actual) in shadow.pixels.iter().enumerate() {
                let (a, b) = ((i % W) as i32, (i / W) as i32);
                let (u, v) = (a - ox, b - oy);
                let expected = if (22..26).contains(&a) && (15..35).contains(&b) {
                    0xffe0
                } else if !(0..w).contains(&u) || !(0..h).contains(&v) {
                    0
                } else if u >= 42 && v >= 25 {
                    0x001f
                } else if (7..18).contains(&u) && (7..9).contains(&v) {
                    0x07e0
                } else if (x..x + width).contains(&u) && (4..13).contains(&v) {
                    0xf800
                } else {
                    0x1122
                };
                assert_eq!(actual, expected, "{a},{b}: {:?}", shadow.regions);
            }
            std::mem::take(&mut shadow.regions)
        };
        adapter.request(&mount).unwrap();
        drop(mount);
        check(11, 13, 47, 29, -3, 9);
        let render = |edits| wire::encode_render(edits).unwrap().unwrap();
        for i in 0..64 {
            let x = if i % 2 == 0 { 9 } else { -3 };
            adapter.request(&render(vec![edit(0, list(x, 9))])).unwrap();
            let dirty = check(11, 13, 47, 29, x.into(), 9);
            assert_eq!(dirty, [[11, 17, 28, 25]]);
        }
        // A distant jump must not invalidate the unchanged space in between.
        // Exercise both directions with the occluding canvas still mounted.
        for x in [34, -3] {
            adapter.request(&render(vec![edit(0, list(x, 9))])).unwrap();
            let mut dirty = check(11, 13, 47, 29, x.into(), 9);
            dirty.sort_unstable();
            assert_eq!(dirty, [[11, 17, 16, 25], [45, 17, 53, 25]]);
        }
        for bad in [
            edit(2, front.clone()),
            Change {
                size: Some([4097, 1]),
                ..edit(1, front.clone())
            },
            Change {
                text: Some("invalid"),
                ..edit(1, front.clone())
            },
        ] {
            assert!(
                adapter
                    .request(&render(vec![edit(0, list(7, 8)), bad]))
                    .is_err()
            );
            assert!(check(11, 13, 47, 29, -3, 9).is_empty());
        }
        adapter
            .request(&render(vec![edit(0, list(-3, 0))]))
            .unwrap();
        assert_eq!(check(11, 13, 47, 29, -3, 0), [[11, 17, 16, 25]]);
        adapter
            .request(&render(vec![edit(0, list(i16::MAX, u16::MAX))]))
            .unwrap();
        assert!(check(11, 13, 47, 29, 0, 0).is_empty());
        adapter
            .request(&render(vec![Change {
                position: Some([51, 44]),
                size: Some([50, 33]),
                ..edit(0, list(41, 20))
            }]))
            .unwrap();
        check(51, 44, 50, 33, 41, 20);
        adapter
            .request(&render(vec![edit(0, list(41, 20))]))
            .unwrap();
        assert!(check(51, 44, 50, 33, 41, 20).is_empty());
        adapter.request(&[wire::UNMOUNT]).unwrap();
        lv::lv_refr_now(d);
        assert!(s.borrow().pixels.iter().all(|&c| c == 0));
        assert_eq!(lv::lv_obj_get_child_count(root.as_ptr()), 0);
        drop(adapter);
        lv::lv_display_delete(d);
        lv::lv_deinit();
    }
}
