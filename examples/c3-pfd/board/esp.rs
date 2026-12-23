use crate::Sample;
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
    fn wait_frame(elapsed: u32);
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
pub fn pace(elapsed: u32) {
    unsafe { wait_frame(elapsed) }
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
pub unsafe fn send<'a>(
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    rows: impl Iterator<Item = &'a [u8]>,
    packed: bool,
) {
    assert!(w * h <= 240 * 16);
    let dst = core::slice::from_raw_parts_mut(pfd_buffer(), w * h);
    let mut count = 0;
    for (r, p) in rows.zip(dst.chunks_exact_mut(w)) {
        super::strips::wire_row(r, p, packed);
        count += 1;
    }
    assert_eq!(count, h);
    transmit(x, y, w, h);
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
