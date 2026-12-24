use core::cell::RefCell;
use pfd_native::paint::{Frame, ZONES};
use rs_lvgl::sys as lv;

thread_local! {pub(crate) static SCREEN:RefCell<Vec<u8>>=RefCell::new(vec![0;240*320*2]);}

/// # Safety
/// Both pointers must belong to the live display on the calling UI thread.
/// The previous flush must be complete before the full reference refresh.
pub(crate) unsafe fn verify(
    frame: &RefCell<Frame>,
    windows: &RefCell<Vec<(i32, i32, usize, usize)>>,
    screen: *mut lv::lv_obj_t,
    disp: *mut lv::lv_display_t,
    live: bool,
    engine: i32,
    k: i32,
    i: usize,
    prep: u32,
    total: u32,
    (io, px, flush): (u32, u32, u32),
) {
    SCREEN.with(|p| {
        print!("WIRE {engine} {k} {i} {prep} {total}");
        for (x, y, w, h) in windows.borrow().iter() {
            print!(" {x},{y},{w},{h}");
        }
        println!();
        let shadow = p.borrow().clone();
        if !live && k == 5 {
            assert!(shadow == std::fs::read(format!("out/ref-0-{i}")).unwrap());
        }

        if [0, 9, 23, 47].contains(&i)
            || (live
                && (i < 6 || [24, 40, 48, 59, 60, 71, 72, 76, 80, 84, 96, 101, 119].contains(&i)))
        {
            std::fs::write(format!("out/{engine}-{k}-{i}.565"), &shadow).unwrap();
        }
        frame.borrow_mut().clear_index();
        // Independent full damage oracle, outside the measured spans.
        unsafe {
            lv::lv_obj_invalidate(screen);
            lv::lv_refr_now(disp);
        }
        let wide = frame.borrow().surface()[2] == 320;
        let mut d = [0; 6];
        for (j, (a, b)) in p
            .borrow()
            .chunks_exact(2)
            .zip(shadow.chunks_exact(2))
            .enumerate()
        {
            if a != b {
                if wide {
                    d[0] += 1;
                    continue;
                }
                let (x, y) = ((j % 240) as i32, (j / 240) as i32);
                for (i, [u, v, w, h]) in ZONES.iter().copied().enumerate() {
                    if x >= u && x < u + w && y >= v && y < v + h {
                        d[i] += 1;
                    }
                }
            }
        }
        println!(
            "DM {k} {i} {} {} {} {} {} {}",
            d[0], d[1], d[2], d[3], d[4], d[5]
        );
        assert_eq!(d, [0; 6], "damage {k}/{i}");
        if live {
            assert!(shadow.iter().any(|&v| v != 0));
        } else if engine == 0 {
            std::fs::write(format!("out/ref-{k}-{i}"), &shadow).unwrap();
        } else {
            let base = std::fs::read(format!("out/ref-{k}-{i}")).unwrap();
            let diff = base
                .chunks_exact(2)
                .zip(shadow.chunks_exact(2))
                .filter(|(a, b)| a != b)
                .count();
            println!("DIFF {k} {i} {diff}");
            assert_eq!(diff, 0, "mode={engine} scenario={k} frame={i}");
        }
        println!(
            "HOST {engine} {k} {i} {prep} {} {io} {px} {flush}",
            total - prep - io
        );
    });
}
