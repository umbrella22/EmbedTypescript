use crate::diagnostics::Sample;
use core::alloc::{GlobalAlloc, Layout};
use escope_protocol as scope;
extern "C" {
    fn probe_alloc(size: usize, align: usize) -> *mut u8;
    fn probe_free(ptr: *mut u8, size: usize);
    fn probe_fail(line: u32) -> !;
    fn clock_us() -> u32;
    static mut pfd_measuring: bool;
    fn select_staging(alternate: bool);
    fn light_report(round: i32, engine: i32, scene: i32, s: *const Sample);
    fn account(slot: u32, usec: u32);
    fn pfd_buffer() -> *mut u16;
    fn drain_transfer();
    fn measure_bus();
    fn transmit(x: i32, y: i32, w: usize, h: usize);
    fn wait_frame(elapsed: u32, sensors: bool, prep: u32, pixels: u32);
    fn summarize(
        engine: i32,
        k: i32,
        s: *const Sample,
        n: usize,
        heap: *mut u32,
        backend: *const u32,
    );
    fn scope_packet(p: *const u8, len: usize);
    fn sample_end();
    fn mark_frame(index: usize, plan: u32);
    fn stop_trace();
}
struct Heap;
// SAFETY: a single UI task uses the IDF aligned internal allocator and matching free.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        probe_alloc(l.size(), l.align())
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        probe_free(p, l.size())
    }
}
#[global_allocator]
static ALLOC: Heap = Heap;
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    unsafe { probe_fail(info.location().map_or(0, |p| p.line())) }
}
pub fn now() -> u32 {
    unsafe { clock_us() }
}
pub fn pace(elapsed: u32, sensors: bool, prep: u32, pixels: u32) {
    // SAFETY: the UI owner has drained DMA. Only scalar measurements cross.
    unsafe { wait_frame(elapsed, sensors, prep, pixels) }
}
pub fn selected_page() -> i32 {
    extern "C" {
        fn gallery_page() -> i32;
    }
    // SAFETY: console and display use the same UI task.
    unsafe { gallery_page() }
}
pub fn gallery(
    page: i32,
    step: u32,
    prep: u32,
    work: u32,
    pixels: u32,
    flushes: u32,
    commands: u32,
) -> bool {
    extern "C" {
        fn gallery_complete(
            page: i32,
            step: u32,
            prep: u32,
            work: u32,
            pixels: u32,
            flushes: u32,
            commands: u32,
        ) -> bool;
    }
    // SAFETY: DMA is drained and only scalar measurements cross the boundary.
    unsafe { gallery_complete(page, step, prep, work, pixels, flushes, commands) }
}
pub fn done() {
    unsafe { sample_end() }
}
pub fn unexpected_flush() -> ! {
    // SAFETY: the target never refreshes the reference display.
    unsafe { probe_fail(8) }
}
pub fn drain() {
    // SAFETY: called only by the UI owner. The wait is idempotent.
    unsafe { drain_transfer() }
}
pub fn bus_control() {
    // SAFETY: the previous refresh ended on a drained 240x16 bottom strip.
    unsafe { measure_bus() }
}
#[inline]
pub fn profiling() -> bool {
    // SAFETY: the sole UI task toggles the flag only between passes.
    unsafe { pfd_measuring }
}
pub fn staging(dual: bool) {
    // SAFETY: select at a drained pass boundary. The driver checks it.
    unsafe { select_staging(dual) }
}
pub fn light(round: i32, engine: i32, scene: i32, samples: &[Sample; 48]) {
    // SAFETY: synchronous read of exactly 48 repr(C) records.
    unsafe { light_report(round, engine, scene, samples.as_ptr()) }
}
/// # Safety
/// Only the sole UI task may acquire a staging slot. The driver drains
/// a single slot before reuse or lends the other slot while DMA runs.
/// Finish copying before transmit and drain the last write on frame exit.
pub unsafe fn send(window: &rs_lvgl::transfer::Rgb565Window<'_>) {
    let area = window.panel_area();
    let width = (area.x2 - area.x1 + 1) as usize;
    let height = (area.y2 - area.y1 + 1) as usize;
    let count = window.pixel_count();
    assert!(count <= crate::renderer::SLOT_PIXELS);
    // SAFETY: the sole display task holds the idle slot until transmit.
    let dst = unsafe { core::slice::from_raw_parts_mut(pfd_buffer(), count) };
    window
        .pack(dst, rs_lvgl::transfer::Rgb565Order::Swapped)
        .unwrap();
    // SAFETY: the validated window exactly matches the initialized payload.
    unsafe { transmit(area.x1, area.y1, width, height) };
}
pub fn producer(phases: [u32; 7], mask: u8, commands: u32) {
    for (i, us) in phases.into_iter().enumerate() {
        if i > 0 && mask & (1 << (i - 1)) == 0 {
            continue;
        }
        // SAFETY: panel.c dedicates slots 8..15 to these seven phases.
        unsafe {
            account(8 + i as u32, us);
        }
    }
    // SAFETY: slot 15 counts submitted commands, including zero-command steps.
    unsafe {
        account(15, commands);
    }
}
pub fn report(engine: i32, k: i32, s: &[Sample], backend: &[u32; 7]) {
    let mut heap = [0u32; 3];
    // SAFETY: report reads repr(C) samples synchronously and writes three counters.
    unsafe {
        summarize(
            engine,
            k,
            s.as_ptr(),
            s.len(),
            heap.as_mut_ptr(),
            backend.as_ptr(),
        )
    }
    let last = s.last().unwrap();
    let value = scope::Metrics {
        uptime_ms: (now() / 1000).into(),
        heap_free: Some(heap[0].into()),
        heap_min_free: Some(heap[1].into()),
        heap_largest_free: Some(heap[2].into()),
        frame_ms: Some((last.build + last.render + last.io + 500) / 1000),
        ..Default::default()
    };
    let mut data = [0; 128];
    let size = scope::encode_payload(&value, &mut data).unwrap();
    let mut packet = [0; 256];
    let len = scope::encode_frame(
        &scope::Envelope {
            version: scope::VERSION,
            kind: scope::Kind::Event,
            session: 1,
            id: (engine * 6 + k + 1) as u32,
            op: scope::Operation::Metrics as u16,
            status: scope::Status::Ok,
            payload: &data[..size],
        },
        &mut packet,
    )
    .unwrap();
    // SAFETY: the UART formatter consumes the entire slice before returning.
    unsafe { scope_packet(packet.as_ptr(), len) }
}

pub fn mark(i: usize, plan: u32) {
    unsafe { mark_frame(i, plan) }
}

pub fn stop_sampling() {
    unsafe { stop_trace() }
}

#[cfg(feature = "frame-trace")]
pub fn trace_plan(
    start: u32,
    prep: u32,
    frame: &pfd_native::paint::Frame,
    damage: Option<&pfd_native::damage::Damage>,
) {
    extern "C" {
        fn pfd_trace_active() -> bool;
        fn pfd_trace_plan(plan: u32, area: u32, strips: u32);
    }
    // SAFETY: the same owner advances the trace only after DMA drains.
    if !unsafe { pfd_trace_active() } {
        return;
    }
    let plan = now().wrapping_sub(start).wrapping_sub(prep);
    // Estimate without altering the actual strip sequence. A split transfer
    // can send fewer pixels than its bounding box.
    let (mut area, mut strips) = (0, 0);
    if let Some(d) = damage {
        for [x, y, w, h] in d.tapes() {
            let a = frame.transfer_area(rs_lvgl::Area {
                x1: x,
                y1: y,
                x2: x + w - 1,
                y2: y + h - 1,
            });
            area += ((a.x2 - a.x1 + 1) * (a.y2 - a.y1 + 1)) as u32;
            strips += 1;
        }
    } else {
        (area, strips) = (240 * 320, 20);
    }
    // SAFETY: scalar arguments only, no DMA lease or transfer pending.
    unsafe { pfd_trace_plan(plan, area, strips) }
}
