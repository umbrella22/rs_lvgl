//! Standalone EmbedTS display v1 adapter for this opaque six-panel workload.
use crate::paint::Frame;
use core::{cell::RefCell, future::poll_fn, task::Poll};
use embedts_app::sdk;
pub struct Host<'a> {
    frame: &'a RefCell<Frame>,
    marks: core::cell::Cell<[u32; 6]>,
    zones: core::cell::Cell<u8>,
    mode: core::cell::Cell<i32>,
}
impl<'a> Host<'a> {
    pub fn new(frame: &'a RefCell<Frame>) -> Self {
        Self {
            frame,
            marks: Default::default(),
            zones: Default::default(),
            mode: Default::default(),
        }
    }

    pub fn select(&self, mode: i32) {
        self.mode.set(mode);
    }

    // Unsubmitted panels have zero duration. Time up to the first
    // emitted command, including a completely empty step, is setup.
    pub fn phases(&self, start: u32, elapsed: u32, require_all: bool) -> ([u32; 7], u8) {
        let mask = self.zones.get();
        if require_all {
            assert_eq!(mask, 63, "incomplete scene entry");
        }
        let marks = self.marks.get();
        let mut end = start.wrapping_add(elapsed);
        let mut times = [0; 7];
        for z in (0..6).rev() {
            if mask & (1 << z) != 0 {
                times[z + 1] = end.wrapping_sub(marks[z]);
                end = marks[z];
            }
        }
        times[0] = end.wrapping_sub(start);
        (times, mask)
    }
}
impl sdk::Host for Host<'_> {
    fn local_supports(&self, name: &str, v: u16) -> Option<bool> {
        Some(
            v == 1
                && match name {
                    "display" => true,
                    "pfd.panels" => self.mode.get() >= 3,
                    "pfd.rates" => self.mode.get() >= 3,
                    _ => false,
                },
        )
    }
    fn print(&self, _: &str) {}
    fn now_ms(&self) -> u64 {
        (crate::now() / 1000) as u64
    }
    async fn sleep(&self, _: u32) -> sdk::Result<()> {
        Err("unsupported sleep".into())
    }
    fn open(&self) -> sdk::Result<sdk::Info> {
        Ok(sdk::Info {
            f_width: 240.,
            f_height: 320.,
            f_bpp: 16.,
            f_framebuffer_count: 0.,
        })
    }
    fn begin(&self, c: u32) -> sdk::Result<()> {
        if c & 0xffffff != 0x080e17 {
            return Err("unexpected clear".into());
        }
        self.zones.set(0);
        self.frame.borrow_mut().reset();
        Ok(())
    }
    fn draw(&self, d: sdk::Draw) -> sdk::Result<()> {
        if !matches!(d.operation, 0 | 2 | 6 | 8) {
            return Err("unsupported draw".into());
        }
        let mask = self.zones.get();
        if let Some(z) = (d.operation == 0)
            .then(|| {
                crate::paint::ZONES
                    .iter()
                    .position(|r| d.coordinates[..4] == r[..])
            })
            .flatten()
        {
            if mask >= 1 << z {
                return Err("out-of-order panel".into());
            }
            let mut marks = self.marks.get();
            marks[z] = crate::stamp();
            self.marks.set(marks);
            self.zones.set(mask | 1 << z);
        } else if mask == 0 {
            return Err("missing panel background".into());
        }
        self.frame
            .borrow_mut()
            .push(d.operation, d.coordinates, d.color, "");
        Ok(())
    }
    fn text(&self, x: i32, y: i32, t: &str, size: i32, c: u32) -> sdk::Result<()> {
        if self.zones.get() == 0 || t.len() >= 24 || t.contains('\0') {
            return Err("text capacity".into());
        }
        self.frame.borrow_mut().text(x, y, size, c, t);
        Ok(())
    }
    async fn present(&self) -> sdk::Result<bool> {
        // The owner resumes exactly once after consuming the preceding frame.
        let mut sent = false;
        poll_fn(|_| {
            if core::mem::replace(&mut sent, true) {
                Poll::Ready(Ok(true))
            } else {
                Poll::Pending
            }
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use embedts_app::sdk::Host as _;
    #[test]
    fn capabilities_and_sparse_timing() {
        let frame = RefCell::new(Frame::default());
        let host = Host::new(&frame);
        assert_eq!(host.local_supports("pfd.panels", 1), Some(false));
        host.select(4);
        assert_eq!(host.local_supports("pfd.panels", 1), Some(true));
        assert_eq!(host.local_supports("pfd.panels", 2), Some(false));
        assert_eq!(host.local_supports("pfd.rates", 1), Some(true));
        host.select(2);
        assert_eq!(host.local_supports("pfd.rates", 1), Some(false));
        assert_eq!(host.phases(42, 100, false), ([100, 0, 0, 0, 0, 0, 0], 0));
        host.zones.set(0b100010);
        host.marks.set([0, 0xffff_fffe, 0, 0, 0, 3]);
        assert_eq!(
            host.phases(0xffff_fffc, 10, false),
            ([2, 0, 5, 0, 0, 0, 3], 34)
        );
    }
}
