use core::num::NonZeroU32;

/// Counts from a bounded sampling period. Supply your own wrapping µs
/// clock. No allocation, clock reads, instrumentation hooks or logging.
///
/// Record immediately after the final transfer drains, including idle
/// steps. Intervals span adjacent *changed* completions, so idle time
/// between updates counts toward elapsed time but never creates frames.
/// Reset the sample between unrelated runs. Each step and the gap between
/// changed completions must be shorter than one clock wrap.
#[derive(Debug, Clone, Copy, Default)]
pub struct FrameStats {
    last: Option<u32>,
    counts: FrameCounts,
}

/// Read-only sample totals from [FrameStats::counts].
#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct FrameCounts {
    /// Completed steps that sent pixels.
    pub frames: u32,
    /// Steps with no transfers.
    pub idle: u32,
    /// Work over budget among changed steps.
    pub missed: u32,
    /// Completion intervals over budget, including pacing.
    pub late: u32,
    /// Sum of changed-step work, excluding pacing.
    pub work_us: u64,
    /// Sum of the `frames - 1` intervals, including pacing.
    pub elapsed_us: u64,
    /// Total payload pixels sent, counting overlapping windows separately.
    pub pixels: u64,
    /// Number of panel submissions, independent of LVGL flush count.
    pub windows: u64,
}

impl FrameStats {
    /// Current totals. For completions per second divide one million times
    /// `frames - 1` by `elapsed_us` when both are positive.
    pub fn counts(&self) -> &FrameCounts {
        &self.counts
    }

    /// Record a step. Returns false without mutation for inconsistent
    /// counts or an exhausted sample counter. Exactly on budget is on time.
    #[must_use]
    pub fn record(
        &mut self,
        start_us: u32,
        done_us: u32,
        pixels: u32,
        windows: u32,
        budget_us: NonZeroU32,
    ) -> bool {
        if pixels == 0 && windows == 0 {
            let Some(idle) = self.counts.idle.checked_add(1) else {
                return false;
            };
            self.counts.idle = idle;
            return true;
        }
        if windows == 0 || windows > pixels || self.counts.frames == u32::MAX {
            return false;
        }
        let work = done_us.wrapping_sub(start_us);
        if let Some(last) = self.last {
            let interval = done_us.wrapping_sub(last);
            if interval < work {
                return false;
            }
            self.counts.elapsed_us += u64::from(interval);
            self.counts.late += u32::from(interval > budget_us.get());
        }
        self.last = Some(done_us);
        self.counts.frames += 1;
        self.counts.work_us += u64::from(work);
        self.counts.missed += u32::from(work > budget_us.get());
        self.counts.pixels += u64::from(pixels);
        self.counts.windows += u64::from(windows);
        true
    }
}
