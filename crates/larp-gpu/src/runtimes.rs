//! The times between presents of the whole run.
//!
//! The line every few seconds has the percentiles of those seconds
//! (`host`, `Meter::intervals_line`), and percentiles of parts do not add
//! up to the run's. Here every time is counted by tenths of a millisecond
//! up to a second, anything longer in the last count, and the line says
//! the run so far: the last such line of a log is the run's figure, the one
//! to set beside another run's.

pub(crate) struct RunTimes {
    counts: Vec<u32>,
    frames: u64,
    longest_us: u32,
}

/// A second, in tenths of a millisecond.
const LAST: usize = 10_000;

impl RunTimes {
    pub(crate) fn new() -> Self {
        RunTimes { counts: vec![0; LAST + 1], frames: 0, longest_us: 0 }
    }

    /// A present `us` microseconds after the one before.
    pub(crate) fn add(&mut self, us: u32) {
        self.counts[(us as usize / 100).min(LAST)] += 1;
        self.frames += 1;
        self.longest_us = self.longest_us.max(us);
    }

    /// The times counted: the run's frames, less the first.
    pub(crate) fn frames(&self) -> u64 {
        self.frames
    }

    /// The time `share` of the frames did not exceed, in milliseconds to a
    /// tenth (1000: a second or longer).
    fn at(&self, share: f64) -> f64 {
        let rank = (self.frames.saturating_sub(1) as f64 * share).round() as u64;
        let mut seen = 0;
        let tenths = self.counts.iter().position(|&n| {
            seen += u64::from(n);
            seen > rank
        });
        tenths.unwrap_or(LAST) as f64 / 10.0
    }

    /// How many frames took `ms` milliseconds or longer.
    fn took(&self, ms: usize) -> u64 {
        self.counts[ms * 10..].iter().map(|&n| u64::from(n)).sum()
    }

    pub(crate) fn line(&self) {
        if self.frames == 0 {
            return;
        }
        tracing::info!(
            "times between presents over the run: {} frames, median {:.1} ms, 99th percentile {:.1}, 99.9th {:.1}, \
             longest {:.1}; {} frames took 50 ms or longer, {} took 100 ms or longer",
            self.frames,
            self.at(0.5),
            self.at(0.99),
            self.at(0.999),
            f64::from(self.longest_us) / 1e3,
            self.took(50),
            self.took(100),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::RunTimes;

    #[test]
    fn percentiles_and_counts_of_long_frames() {
        let mut run = RunTimes::new();
        for _ in 0..990 {
            run.add(16_600);
        }
        for _ in 0..9 {
            run.add(60_000);
        }
        run.add(2_500_000);
        assert_eq!(run.at(0.5), 16.6);
        assert_eq!(run.at(0.99), 16.6);
        assert_eq!(run.at(0.999), 60.0);
        assert_eq!(run.at(1.0), 1000.0);
        assert_eq!((run.took(50), run.took(100)), (10, 1));
        assert_eq!(run.longest_us, 2_500_000);
    }
}
