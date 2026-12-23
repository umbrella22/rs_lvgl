#![cfg_attr(target_os = "none", no_std)]
extern crate alloc;
#[cfg(target_os = "none")]
mod esp;
mod strips;
use pfd_native::native;
use pfd_native::paint;
#[cfg(feature = "tsx")]
mod ts;
use alloc::{rc::Rc, vec};
use core::cell::{Cell, RefCell};
use paint::Frame;
#[cfg(not(target_os = "none"))]
use paint::ZONES;
use pfd_native::damage::Damage;
#[cfg(target_os = "none")]
mod profile;
use rs_lvgl::{sys as lv, ColorFormat, DisplayBuffers, DisplayBuilder, PixelBuffer};
const N: usize = 48;
const TSX: i32 = 3;
const LAST: i32 = 6;
const LIVE: i32 = 3 * (LAST + 1);

#[inline]
fn stamp() -> u32 {
    #[cfg(target_os = "none")]
    if !esp::profiling() {
        return 0;
    }
    now()
}

// Replay identical scenes forward and backward after the checked pass.
fn mode(pass: i32) -> i32 {
    match pass {
        0..=6 => pass,
        7..=13 => pass - 7,
        14..=20 => 20 - pass,
        _ => LAST,
    }
}
extern "C" {
    fn pfd_counts(out: *mut u32);
    fn pfd_draw(
        layer: *mut lv::lv_layer_t,
        cmd: *const paint::Cmd,
        bounds: *const lv::lv_area_t,
        mode: i32,
    );
}

#[cfg(not(target_os = "none"))]
fn now() -> u32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u32
}
#[cfg(target_os = "none")]
use esp::now;

#[cfg(target_os = "none")]
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Sample {
    build: u32,
    render: u32,
    io: u32,
    px: u32,
    flush: u32,
    loop_us: u32,
}
#[cfg(not(target_os = "none"))]
thread_local! {static SCREEN:RefCell<Vec<u8>>=RefCell::new(vec![0;240*320*2]);}
fn run() {
    // SAFETY: single owner, ready heap and panel. No other native caller.
    let _runtime = unsafe { rs_lvgl::Lvgl::init() }.unwrap();
    let counts = Cell::new((0u32, 0u32, 0u32));
    let frame = Rc::new(RefCell::new(Frame::default()));
    #[cfg(not(target_os = "none"))]
    let windows = RefCell::new(Vec::new());
    // Scratch is the only panel producer. LVGL needs a live display for
    // font and layer state. The host also uses it for the full-frame oracle,
    // whose AA clips require the original 16 rows.
    let rows = if cfg!(target_os = "none") { 1 } else { 16 };
    let buffer = PixelBuffer::Owned(vec![0; 240 * rows * 2].into_boxed_slice());
    let builder = DisplayBuilder::new(240, 320)
        .color_format(ColorFormat::Rgb565)
        .buffers(DisplayBuffers::Single(buffer));
    #[cfg(not(target_os = "none"))]
    let display = builder
        .build(|flush| {
            // SAFETY: the synchronous reference sink consumes rows before return.
            let rows = unsafe { flush.rows() };
            SCREEN.with(|p| {
                let mut p = p.borrow_mut();
                for (dy, r) in rows.enumerate() {
                    let idx = ((flush.area.y1 as usize + dy) * 240 + flush.area.x1 as usize) * 2;
                    p[idx..idx + r.len()].copy_from_slice(r);
                }
            });
        })
        .unwrap();
    #[cfg(target_os = "none")]
    let display = builder.build(|_| esp::unexpected_flush()).unwrap();
    let disp = display.raw().as_ptr();
    let next = RefCell::new(Frame::default());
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
    #[cfg(feature = "tsx")]
    let host = ts::Host::new(&next);
    #[cfg(feature = "tsx")]
    let mut vm = embedts_app::instance::Instance::default();
    let mut scratch = strips::Scratch::default();
    let geometry = native::Geometry::default();
    let mut pass = 0i32;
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
            #[cfg(all(feature = "tsx", not(target_os = "none")))]
            let mut submitted = [0usize; 7];
            #[cfg(target_os = "none")]
            let mut previous = 0;
            for i in 0..N {
                #[cfg(not(target_os = "none"))]
                windows.borrow_mut().clear();
                let start = now();
                #[cfg(target_os = "none")]
                {
                    if i > 0 {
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
                        let status = if pass == TSX && k == 0 && i == 0 {
                            vm.start(run(&host, &Value::Null))
                        } else {
                            vm.poll()
                        };
                        if let core::task::Poll::Ready(r) = status {
                            panic!("TSX stopped: {:?}", r)
                        }
                    }
                }
                let prep = if checked {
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
                let full = i == 0 || k == 5;
                let damage = {
                    let mut next = next.borrow_mut();
                    let mut front = frame.borrow_mut();
                    let damage = if engine >= TSX && i != 0 {
                        next.retain_rates(&front);
                        Damage::prepare_patch(&mut front, &mut next, true, full)
                    } else {
                        Damage::prepare(&front, &mut next, 3, full)
                    };
                    #[cfg(not(target_os = "none"))]
                    if engine >= TSX {
                        let mut reference = Frame::default();
                        native::render(&mut reference, k, i as i32, Some(&geometry));
                        assert!(
                            reference.same_commands(&next),
                            "TSX commands {engine}/{k}/{i}"
                        );
                    }
                    // SAFETY: compiled with this exact software-only LVGL
                    // provider. All selected kernels complete synchronously.
                    unsafe {
                        let kernel = match engine {
                            3 => 5,     // Short-line cache off
                            2 | 6 => 7, // Include the ground edge mask
                            _ => 6,
                        };
                        next.set_replay(pfd_draw, kernel);
                    }
                    core::mem::swap(&mut *front, &mut *next);
                    damage
                };
                #[cfg(target_os = "none")]
                let plan = if checked {
                    now().wrapping_sub(start) - prep
                } else {
                    0
                };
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
                let (io, px, flush) = counts.get();
                #[cfg(target_os = "none")]
                {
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
                SCREEN.with(|p| {
                    print!("WIRE {engine} {k} {i} {prep} {total}");
                    for (x, y, w, h) in windows.borrow().iter() {
                        print!(" {x},{y},{w},{h}");
                    }
                    println!();
                    let shadow = p.borrow().clone();
                    if k == 5 {
                        assert!(shadow == std::fs::read(format!("out/ref-0-{i}")).unwrap());
                    }

                    if [0, 9, 23, 47].contains(&i) {
                        std::fs::write(format!("out/{engine}-{k}-{i}.565"), &shadow).unwrap();
                    }
                    frame.borrow_mut().clear_index();
                    // Independent full damage oracle, outside the measured spans.
                    unsafe {
                        lv::lv_obj_invalidate(screen);
                        lv::lv_refr_now(disp);
                    }
                    let mut d = [0; 6];
                    for (j, (a, b)) in p
                        .borrow()
                        .chunks_exact(2)
                        .zip(shadow.chunks_exact(2))
                        .enumerate()
                    {
                        if a != b {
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
                    if engine == 0 {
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
                #[cfg(target_os = "none")]
                {
                    if pass == LIVE && k == 0 && i == 0 {
                        esp::done();
                    }
                    esp::pace(total);
                }
            }
            #[cfg(all(feature = "tsx", not(target_os = "none")))]
            if engine >= TSX {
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
        if pass == if cfg!(feature = "tsx") { LAST + 1 } else { TSX } {
            break;
        }
    }
    #[cfg(not(target_os = "none"))]
    unsafe {
        #[cfg(feature = "tsx")]
        vm.stop();
        // All software flushes completed and no caller owns another display alias.
        assert!(lv::lv_obj_remove_event_dsc(screen, hook));
        display.delete();
        _runtime.shutdown();
    }
}
#[cfg(not(target_os = "none"))]
pub fn simulate() {
    run()
}
#[cfg(target_os = "none")]
#[no_mangle]
pub extern "C" fn pfd_start() {
    run()
}

#[cfg(test)]
#[test]
fn replay_modes_and_return_to_tsx() {
    assert_eq!(
        (0..7).map(mode).collect::<Vec<_>>(),
        (0..7).collect::<Vec<_>>()
    );
    assert_eq!(
        (7..14).map(mode).collect::<Vec<_>>(),
        (0..7).collect::<Vec<_>>()
    );
    assert_eq!(
        (14..LIVE).map(mode).collect::<Vec<_>>(),
        (0..7).rev().collect::<Vec<_>>()
    );
    assert_eq!((mode(LIVE), mode(LIVE + 1)), (LAST, LAST));
}
