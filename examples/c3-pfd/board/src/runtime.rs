//! Display lifetime, frame scheduling and the TSX suspension point.
#[cfg(not(target_os = "none"))]
use crate::diagnostics::reference::{self, SCREEN};
#[cfg(feature = "tsx")]
use crate::embedts;
#[cfg(target_os = "none")]
use crate::{diagnostics::Sample, drivers::esp};
use crate::{
    drivers::now,
    renderer,
    renderer::pfd_counts,
    schedule::{mode, LAST, LIVE, N, TSX},
};
use alloc::{rc::Rc, vec};
use core::cell::{Cell, RefCell};
#[cfg(not(target_os = "none"))]
use pfd_native::paint;
use pfd_native::{native, paint::Frame};

#[cfg(not(target_os = "none"))]
use rs_lvgl::sys as lv;
use rs_lvgl::{ColorFormat, DisplayBuffers, DisplayBuilder, PixelBuffer};
#[inline]
pub(crate) fn stamp() -> u32 {
    #[cfg(target_os = "none")]
    if !esp::profiling() {
        return 0;
    }
    now()
}

pub(crate) fn run() {
    // SAFETY: single owner, ready heap and panel. No other native caller.
    let _runtime = unsafe { rs_lvgl::Lvgl::init() }.unwrap();
    let counts = Cell::new((0u32, 0u32, 0u32));
    let frame = Rc::new(RefCell::new(Frame::default()));
    #[cfg(not(target_os = "none"))]
    let windows = RefCell::new(Vec::new());
    // Scratch is the only panel producer. LVGL needs a live display for
    // font and layer state. The host also uses it for the full-frame oracle,
    // whose AA clips require the original 16 rows.
    let next = RefCell::new(Frame::default());
    let create = |width: u32, height: u32| {
        let rows = if cfg!(target_os = "none") { 1 } else { 16 };
        let buffer = PixelBuffer::Owned(vec![0; width as usize * rows * 2].into_boxed_slice());
        let builder = DisplayBuilder::new(width, height)
            .color_format(ColorFormat::Rgb565)
            .buffers(DisplayBuffers::Single(buffer));
        #[cfg(not(target_os = "none"))]
        let display = builder
            .build(move |flush| {
                // SAFETY: the synchronous reference sink consumes rows before return.
                let rows = unsafe { flush.rows() };
                SCREEN.with(|p| {
                    let mut p = p.borrow_mut();
                    for (dy, r) in rows.enumerate() {
                        let idx = ((flush.area.y1 as usize + dy) * width as usize
                            + flush.area.x1 as usize)
                            * 2;
                        p[idx..idx + r.len()].copy_from_slice(r);
                    }
                });
            })
            .unwrap();
        #[cfg(target_os = "none")]
        let display = builder.build(|_| esp::unexpected_flush()).unwrap();
        let disp = display.raw().as_ptr();

        // SAFETY: stable shared cell address until callback removal. No mutations during refresh.
        #[cfg(not(target_os = "none"))]
        let screen = unsafe { lv::lv_display_get_screen_active(disp) };
        #[cfg(not(target_os = "none"))]
        let hook = unsafe {
            lv::lv_obj_add_event_cb(
                screen,
                Some(paint::paint),
                lv::lv_event_code_t_LV_EVENT_DRAW_MAIN,
                Rc::as_ptr(&frame).cast_mut().cast(),
            )
        };
        #[cfg(not(target_os = "none"))]
        assert!(!hook.is_null());
        #[cfg(not(target_os = "none"))]
        return (display, disp, screen, hook);
        #[cfg(target_os = "none")]
        (display, disp)
    };
    #[cfg(target_os = "none")]
    let (_display, disp) = create(240, 320);
    #[cfg(not(target_os = "none"))]
    let portrait = create(240, 320);
    #[cfg(not(target_os = "none"))]
    let landscape = cfg!(feature = "gallery").then(|| create(320, 240));
    #[cfg(feature = "tsx")]
    let host = embedts::Host::new(&next);
    #[cfg(feature = "tsx")]
    let mut vm = embedts_app::instance::Instance::default();
    let mut scratch = renderer::Scratch::default();
    let geometry = native::Geometry::default();
    // The live export declares its board service. Skip benchmark passes and
    // their forced redraws. The original export still takes the replay path.
    #[cfg(feature = "tsx")]
    let live = embedts_app::REQUIRED.contains(&("pfd.snapshot", 1));
    #[cfg(not(feature = "tsx"))]
    let live = false;
    #[cfg(target_os = "none")]
    if live {
        esp::stop_sampling();
    }
    #[cfg(feature = "tsx")]
    let gallery = embedts_app::REQUIRED.contains(&("pfd.gallery", 1));
    #[cfg(not(feature = "tsx"))]
    let gallery = false;
    assert!(
        !gallery || (live && cfg!(feature = "gallery")),
        "gallery export requires --features gallery"
    );
    let mut pass = if live { LIVE } else { 0i32 };
    let mut first = true;
    // A new statistics block on a pinned page keeps its previous frame.
    #[cfg(target_os = "none")]
    let mut page_entry = true;
    #[cfg(not(target_os = "none"))]
    let page_entry = true;
    loop {
        let engine = mode(pass);
        let checked = pass <= LAST;
        #[cfg(target_os = "none")]
        {
            if pass == LAST + 1 {
                esp::stop_sampling();
            }
            esp::staging(matches!(engine, 1 | 2 | 5 | 6));
        }
        #[cfg(all(target_os = "none", not(feature = "tsx")))]
        compile_error!("The combined board probe requires the tsx feature");
        #[cfg(target_os = "none")]
        let mut samples = [Sample::default(); N];
        #[cfg(feature = "tsx")]
        host.select(engine);
        for k in 0..6 {
            #[cfg(target_os = "none")]
            let k = if gallery { esp::selected_page() } else { k };
            #[cfg(all(feature = "tsx", not(target_os = "none")))]
            let mut submitted = [0usize; 7];
            #[cfg(target_os = "none")]
            let mut previous = 0;
            #[cfg(not(target_os = "none"))]
            let &(_, disp, screen, _) = if gallery && matches!(k, 1 | 5) {
                landscape.as_ref().unwrap()
            } else {
                &portrait
            };
            #[cfg(not(target_os = "none"))]
            // SAFETY: both displays stay registered on this single UI thread.
            unsafe {
                lv::lv_display_set_default(disp);
            }
            for i in 0..if gallery { 120 } else { N } {
                #[cfg(feature = "tsx")]
                if gallery {
                    host.scene(k, i);
                }
                #[cfg(not(target_os = "none"))]
                windows.borrow_mut().clear();
                let start = now();
                #[cfg(target_os = "none")]
                {
                    if !gallery && i > 0 {
                        samples[i - 1].loop_us = start.wrapping_sub(previous);
                    }
                    previous = start;
                }
                if engine < TSX {
                    let mut f = next.borrow_mut();
                    f.reset();
                    native::render(&mut f, k, i as i32, Some(&geometry));
                } else {
                    #[cfg(feature = "tsx")]
                    {
                        use embedts_app::{run, Value};
                        let status = if first {
                            vm.start(run(&host, &Value::Null))
                        } else {
                            vm.poll()
                        };
                        if let core::task::Poll::Ready(r) = status {
                            panic!("TSX stopped: {:?}", r)
                        }
                    }
                }
                let prep = if checked || live {
                    now().wrapping_sub(start)
                } else {
                    0
                };
                #[cfg(feature = "tsx")]
                if checked && engine >= TSX {
                    let (phases, mask) = host.phases(start, prep, i == 0);
                    let count = next.borrow().command_count();
                    #[cfg(target_os = "none")]
                    {
                        esp::producer(phases, mask, count as u32);
                    }
                    #[cfg(not(target_os = "none"))]
                    {
                        assert_eq!(phases.iter().sum::<u32>(), prep);
                        if i > 0 {
                            for z in 0..6 {
                                submitted[z] += usize::from(mask >> z & 1);
                            }
                            submitted[6] += count;
                        }
                    }
                }
                counts.set((0, 0, 0));
                let full = if gallery {
                    page_entry && i == 0
                } else if live {
                    first
                } else {
                    i == 0 || k == 5
                };
                if engine >= TSX {
                    first = false;
                }
                let damage = {
                    let mut next = next.borrow_mut();
                    let mut front = frame.borrow_mut();
                    let damage =
                        renderer::prepare(&mut front, &mut next, engine, !live && i != 0, full);
                    #[cfg(not(target_os = "none"))]
                    if !live && engine >= TSX {
                        let mut reference = Frame::default();
                        native::render(&mut reference, k, i as i32, Some(&geometry));
                        assert!(
                            reference.same_commands(&front),
                            "TSX commands {engine}/{k}/{i}"
                        );
                    }
                    damage
                };
                #[cfg(target_os = "none")]
                let plan = if checked {
                    now().wrapping_sub(start) - prep
                } else {
                    0
                };
                #[cfg(all(target_os = "none", feature = "frame-trace"))]
                if live {
                    esp::trace_plan(start, prep, &frame.borrow(), damage.as_ref());
                }
                {
                    // SAFETY: the same UI thread owns the idle display and
                    // the scratch renderer. Its backend queues no LVGL tasks.
                    unsafe {
                        scratch.refresh(
                            &frame.borrow(),
                            disp,
                            damage.as_ref(),
                            true,
                            &counts,
                            #[cfg(not(target_os = "none"))]
                            &windows,
                        );
                    }
                }
                let total = now().wrapping_sub(start);
                #[cfg(not(target_os = "none"))]
                if gallery {
                    println!(
                        "GALLERY {k} {i} {} {} {}",
                        frame.borrow().command_count(),
                        counts.get().1,
                        counts.get().2
                    );
                }
                #[cfg(target_os = "none")]
                let (io, px, flush) = counts.get();
                #[cfg(target_os = "none")]
                if !gallery {
                    samples[i] = Sample {
                        build: prep,
                        render: total - prep - io,
                        io,
                        px,
                        flush,
                        loop_us: total,
                    };
                    if checked {
                        esp::mark(i, plan);
                    }
                }
                #[cfg(not(target_os = "none"))]
                // SAFETY: the active screen and display remain owned by this
                // thread. The desktop renderer completes each flush inline.
                unsafe {
                    reference::verify(
                        &frame,
                        &windows,
                        screen,
                        disp,
                        live,
                        engine,
                        k,
                        i,
                        prep,
                        total,
                        counts.get(),
                    );
                }
                #[cfg(target_os = "none")]
                {
                    if gallery {
                        // A page change discards a partial statistics block.
                        // The next visit starts with a complete redraw.
                        page_entry = esp::gallery(
                            k,
                            i as u32,
                            prep,
                            total,
                            px,
                            flush,
                            frame.borrow().command_count() as u32,
                        );
                        if page_entry {
                            break;
                        }
                        continue;
                    }
                    if pass == LIVE && k == 0 && i == 0 {
                        esp::done();
                    }
                    esp::pace(total, live, prep, px);
                }
            }
            #[cfg(all(feature = "tsx", not(target_os = "none")))]
            if engine >= TSX && !gallery {
                println!("SUBMIT {engine} {k} {submitted:?}");
            }
            let mut backend = [0u32; 7];
            // SAFETY: the UI owner reads seven counters between synchronous frames.
            unsafe {
                pfd_counts(backend.as_mut_ptr());
            }
            #[cfg(not(target_os = "none"))]
            println!("BACKEND {engine} {k} {backend:?}");
            #[cfg(target_os = "none")]
            if pass <= LAST {
                esp::report(engine, k, &samples, &backend);
            } else if pass < LIVE {
                esp::light(pass / (LAST + 1) - 1, engine, k, &samples);
            }
        }
        #[cfg(target_os = "none")]
        if pass == 0 {
            esp::bus_control();
        }
        pass = (pass + 1).min(LIVE + 1);

        #[cfg(not(target_os = "none"))]
        if live || pass == if cfg!(feature = "tsx") { LAST + 1 } else { TSX } {
            break;
        }
    }
    #[cfg(not(target_os = "none"))]
    unsafe {
        #[cfg(feature = "tsx")]
        vm.stop();
        // All software flushes completed and no caller owns another display alias.
        for (display, _, screen, hook) in landscape.into_iter().chain([portrait]) {
            assert!(lv::lv_obj_remove_event_dsc(screen, hook));
            display.delete();
        }
        _runtime.shutdown();
    }
}
