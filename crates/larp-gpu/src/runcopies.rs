//! What keeping host copies of title memory in step cost over the whole
//! run, in every build.
//!
//! On the console the title's memory is the card's. Here the layer asks
//! what the title wrote (`crate::watch`: the write watch, read-only guards
//! on views), carries those bytes into host copies (`crate::shadow`) and
//! puts back what shaders wrote. A diagnostics build says where all of it
//! goes, by phase of a submission and by range (`crate::vmcalls`,
//! `crate::copystat`); a plain build had the frame line's "copies" and
//! "copying back", of the second before the line.
//!
//! Here the sums of the whole run, said once a minute with the times
//! between presents ([`line`]): the last such lines of a log are the run's,
//! the ones to set beside another run's.
//!
//! What it costs the paths it counts: a relaxed add for a count; two reads
//! of the clock around a call into the system, which takes a microsecond
//! or more itself (a write-watch asking 30-70, `crate::watch`). A read of
//! title memory in place has its bytes counted and is not timed: a copy of
//! a few bytes is shorter than a read of the clock. `LARP_COPY_COSTS=0`
//! times nothing and says no line.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use crate::vmcalls::Vm;

/// The sums kept beside the calls into the system ([`CALLS`]).
#[derive(Clone, Copy)]
pub(crate) enum Of {
    /// Bytes of the ranges the write watch was asked about.
    AskedBytes,
    /// Guardings of view memory (`crate::watch`'s `guard`) and the bytes
    /// of the ranges they were about.
    Guardings,
    GuardedBytes,
    /// Writes to guarded blocks the guards' handler took, and the
    /// nanoseconds in the handler (the fault's way there and back is the
    /// system's, and not in it).
    Faults,
    FaultNs,
    /// Microseconds threads waited for the guards' lock, the journal's and
    /// the lock of reads in place and changes of mapping.
    GuardsLockUs,
    JournalLockUs,
    SpansLockUs,
    /// Microseconds reads in place waited for a change of mapping to end,
    /// and changes of mapping for reads in place.
    ReadingWaitUs,
    ChangeWaitUs,
    /// Bytes of title memory read in place, and through the kernel.
    InPlaceBytes,
    KernelBytes,
    /// Title memory copies of the preparing (`crate::host`'s `PREPARING`):
    /// microseconds, bytes.
    CopyUs,
    CopyBytes,
    /// Of those bytes, the refreshes of copies that mirror title memory, by
    /// where the copy is (`crate::shadow`): in the PC's memory, the PC's
    /// side of a copy in the card's memory, mapped in the card's memory.
    RefreshPcBytes,
    RefreshCardBytes,
    RefreshMappedBytes,
    /// Bytes sent up to copies in the card's memory, and fetched from them.
    CardUpBytes,
    CardFetchedBytes,
    /// Snapshots of ranges shaders may write: nanoseconds, bytes.
    SnapshotNs,
    SnapshotBytes,
    /// Bytes compared with their snapshot after submissions.
    ComparedBytes,
    /// What shaders wrote, compared and put back (`crate::host`'s
    /// `COPY_BACK`): microseconds, bytes that differed.
    BackUs,
    BackBytes,
    /// Submissions (`crate::host`'s `SUBMISSION_US`): microseconds
    /// preparing them, and waiting for the card.
    PreparingUs,
    CardWaitUs,
}
const SUMS: usize = Of::CardWaitUs as usize + 1;

/// The calls into the system `crate::vmcalls::timed` counts, by kind.
const KINDS: usize = Vm::ReadInPlace as usize;

static SUM: [AtomicU64; SUMS] = [const { AtomicU64::new(0) }; SUMS];
/// Per kind of call: calls, nanoseconds.
static CALLS: [[AtomicU64; 2]; KINDS] = [const { [const { AtomicU64::new(0) }; 2] }; KINDS];

/// Whether calls are timed and the lines said: not with `LARP_COPY_COSTS`
/// `0` or `off`. (Nothing is logged here: the first asker may be anyone.)
#[inline]
pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LARP_COPY_COSTS").is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("off")))
}

#[inline]
pub(crate) fn add(of: Of, n: u64) {
    SUM[of as usize].fetch_add(n, Relaxed);
}

/// A call into the system of kind `kind` took `took`. A read in place is
/// no call.
#[inline]
pub(crate) fn called(kind: Vm, took: std::time::Duration) {
    if let Some(c) = CALLS.get(kind as usize) {
        c[0].fetch_add(1, Relaxed);
        c[1].fetch_add(took.as_nanos() as u64, Relaxed);
    }
}

/// The sums now: [`SUM`], then [`CALLS`].
fn taken() -> ([u64; SUMS], [[u64; 2]; KINDS]) {
    (std::array::from_fn(|i| SUM[i].load(Relaxed)), std::array::from_fn(|k| [0, 1].map(|i| CALLS[k][i].load(Relaxed))))
}

/// A sum so far (`crate::framecosts` takes the guards' at each present).
pub(crate) fn sum(of: Of) -> u64 {
    SUM[of as usize].load(Relaxed)
}

/// For tests: the calls of a kind so far.
#[cfg(test)]
pub(crate) fn calls(kind: Vm) -> u64 {
    CALLS[kind as usize][0].load(Relaxed)
}

/// The run's lines for `frames` presented frames: `sum` and `calls` as
/// [`taken`] gives them, every figure divided by the frames.
fn lines(frames: u64, sum: &[u64; SUMS], calls: &[[u64; 2]; KINDS]) -> [String; 7] {
    let shown = frames;
    let frames = frames.max(1) as f64;
    let per = |of: Of| sum[of as usize] as f64 / frames;
    // Calls of `kinds` a frame, and their milliseconds.
    let of = |kinds: &[Vm]| {
        let [n, ns] = [0, 1].map(|i| kinds.iter().map(|&k| calls[k as usize][i]).sum::<u64>());
        (n as f64 / frames, ns as f64 / 1e6 / frames)
    };
    let views = [Vm::Map, Vm::Unmap, Vm::Split, Vm::SplitFailed];
    let all = of(&[Vm::Watch, Vm::WatchFailed, Vm::Protect, Vm::Query, Vm::Read, Vm::Write, Vm::Map, Vm::Unmap, Vm::Split, Vm::SplitFailed]);
    let watch = of(&[Vm::Watch, Vm::WatchFailed]);
    let (protect, query, read, write, views) = (of(&[Vm::Protect]), of(&[Vm::Query]), of(&[Vm::Read]), of(&[Vm::Write]), of(&views));
    let mb = |of: Of| per(of) / 1e6;
    let ms = |of: Of| per(of) / 1e3;
    let ms_of_ns = |of: Of| per(of) / 1e6;
    [
        format!(
            "title memory's copies over the run, per frame ({shown} frames): calls into the system {:.1} taking \
             {:.3} ms: write-watch askings {:.1} ({:.3} ms; {:.2} refused) about {:.1} MB",
            all.0,
            all.1,
            watch.0,
            watch.1,
            of(&[Vm::WatchFailed]).0,
            mb(Of::AskedBytes),
        ),
        format!(
            "  protection changes {:.1} ({:.3} ms), queries {:.1} ({:.3} ms), reads through the kernel {:.1} ({:.3} \
             ms), writes through it {:.1} ({:.3} ms), the runtime's changes of views {:.1} ({:.3} ms)",
            protect.0, protect.1, query.0, query.1, read.0, read.1, write.0, write.1, views.0, views.1,
        ),
        format!(
            "  title memory read {:.3} MB through the kernel and {:.3} MB in place; guardings of view memory {:.1} \
             about {:.1} MB, writes the guards took {:.2} ({:.3} ms in the handler)",
            mb(Of::KernelBytes),
            mb(Of::InPlaceBytes),
            per(Of::Guardings),
            mb(Of::GuardedBytes),
            per(Of::Faults),
            ms_of_ns(Of::FaultNs),
        ),
        format!(
            "  waits, all threads: guards' lock {:.3} ms, journal's lock {:.3} ms, lock of reads in place and \
             mapping changes {:.3} ms, reads in place for mapping changes {:.3} ms, mapping changes for reads in \
             place {:.3} ms",
            ms(Of::GuardsLockUs),
            ms(Of::JournalLockUs),
            ms(Of::SpansLockUs),
            ms(Of::ReadingWaitUs),
            ms(Of::ChangeWaitUs),
        ),
        format!(
            "  copies {:.3} MB in {:.3} ms; sent up to copies in the card's memory {:.3} MB, fetched from them {:.3} \
             MB; ranges shaders write: snapshots {:.3} MB in {:.3} ms, compared {:.3} MB, put back {:.3} MB in {:.3} ms",
            mb(Of::CopyBytes),
            ms(Of::CopyUs),
            mb(Of::CardUpBytes),
            mb(Of::CardFetchedBytes),
            mb(Of::SnapshotBytes),
            ms_of_ns(Of::SnapshotNs),
            mb(Of::ComparedBytes),
            mb(Of::BackBytes),
            ms(Of::BackUs),
        ),
        format!(
            "  of the copies, refreshes of copies that mirror title memory: {:.3} MB into copies in the PC's memory, \
             {:.3} MB into the PC's side of copies in the card's memory, {:.3} MB into copies mapped in the card's \
             memory",
            mb(Of::RefreshPcBytes),
            mb(Of::RefreshCardBytes),
            mb(Of::RefreshMappedBytes),
        ),
        format!(
            "  submissions: preparing {:.3} ms, waiting for the card {:.3} ms",
            ms(Of::PreparingUs),
            ms(Of::CardWaitUs),
        ),
    ]
}

/// The run's lines so far, over `frames` presented frames (`host`, the
/// frame meter, once a minute): the last of a log are the run's.
pub(crate) fn line(frames: u64) {
    if !on() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| tracing::info!("title memory's copies: their costs are not counted (LARP_COPY_COSTS=0)"));
        return;
    }
    if frames == 0 {
        return;
    }
    let (sum, calls) = taken();
    for line in lines(frames, &sum, &calls) {
        tracing::info!("{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every figure is the run's sum over the frames, in the line's unit.
    #[test]
    fn sums_are_said_per_frame_in_the_lines_units() {
        let mut sum = [0u64; SUMS];
        let mut calls = [[0u64; 2]; KINDS];
        let frames = 1000;
        // 2,644 askings a frame of 40 us each, 4 of them refused, about
        // 500 MB.
        calls[Vm::Watch as usize] = [2_640 * frames, 2_640 * frames * 40_000];
        calls[Vm::WatchFailed as usize] = [4 * frames, 4 * frames * 40_000];
        sum[Of::AskedBytes as usize] = 500_000_000 * frames;
        calls[Vm::Protect as usize] = [2_000 * frames, 2_000 * frames * 1_500];
        calls[Vm::Query as usize] = [16 * frames, 16 * frames * 600];
        calls[Vm::Read as usize] = [100 * frames, 100 * frames * 2_500];
        sum[Of::KernelBytes as usize] = 6_400_000 * frames;
        sum[Of::InPlaceBytes as usize] = 57_000_000 * frames;
        calls[Vm::Write as usize] = [10 * frames, 10 * frames * 3_000];
        calls[Vm::Map as usize] = [600 * frames, 600 * frames * 5_000];
        calls[Vm::Unmap as usize] = [400 * frames, 400 * frames * 5_000];
        calls[Vm::Split as usize] = [90 * frames, 90 * frames * 1_000];
        calls[Vm::SplitFailed as usize] = [10 * frames, 10 * frames * 1_000];
        sum[Of::Guardings as usize] = 3_000 * frames;
        sum[Of::GuardedBytes as usize] = 10_000_000_000 * frames;
        sum[Of::Faults as usize] = 250 * frames;
        sum[Of::FaultNs as usize] = 250 * frames * 4_000;
        sum[Of::GuardsLockUs as usize] = 1_250 * frames;
        sum[Of::JournalLockUs as usize] = 500 * frames;
        sum[Of::SpansLockUs as usize] = 125 * frames;
        sum[Of::ReadingWaitUs as usize] = 2_000 * frames;
        sum[Of::ChangeWaitUs as usize] = 3_000 * frames;
        sum[Of::CopyBytes as usize] = 63_400_000 * frames;
        sum[Of::CopyUs as usize] = 45_500 * frames;
        sum[Of::RefreshPcBytes as usize] = 21_250_000 * frames;
        sum[Of::RefreshCardBytes as usize] = 12_000_000 * frames;
        sum[Of::RefreshMappedBytes as usize] = 9_500_000 * frames;
        sum[Of::CardUpBytes as usize] = 12_000_000 * frames;
        sum[Of::CardFetchedBytes as usize] = 1_500_000 * frames;
        sum[Of::SnapshotBytes as usize] = 8_000_000 * frames;
        sum[Of::SnapshotNs as usize] = 1_750_000 * frames;
        sum[Of::ComparedBytes as usize] = 8_000_000 * frames;
        sum[Of::BackBytes as usize] = 2_500_000 * frames;
        sum[Of::BackUs as usize] = 6_250 * frames;
        sum[Of::PreparingUs as usize] = 60_000 * frames;
        sum[Of::CardWaitUs as usize] = 11_000 * frames;
        let said = lines(frames, &sum, &calls);
        assert_eq!(
            said,
            [
                "title memory's copies over the run, per frame (1000 frames): calls into the system 5870.0 taking \
                 114.150 ms: write-watch askings 2644.0 (105.760 ms; 4.00 refused) about 500.0 MB",
                "  protection changes 2000.0 (3.000 ms), queries 16.0 (0.010 ms), reads through the kernel 100.0 \
                 (0.250 ms), writes through it 10.0 (0.030 ms), the runtime's changes of views 1100.0 (5.100 ms)",
                "  title memory read 6.400 MB through the kernel and 57.000 MB in place; guardings of view memory \
                 3000.0 about 10000.0 MB, writes the guards took 250.00 (1.000 ms in the handler)",
                "  waits, all threads: guards' lock 1.250 ms, journal's lock 0.500 ms, lock of reads in place and \
                 mapping changes 0.125 ms, reads in place for mapping changes 2.000 ms, mapping changes for reads in \
                 place 3.000 ms",
                "  copies 63.400 MB in 45.500 ms; sent up to copies in the card's memory 12.000 MB, fetched from them \
                 1.500 MB; ranges shaders write: snapshots 8.000 MB in 1.750 ms, compared 8.000 MB, put back 2.500 \
                 MB in 6.250 ms",
                "  of the copies, refreshes of copies that mirror title memory: 21.250 MB into copies in the PC's \
                 memory, 12.000 MB into the PC's side of copies in the card's memory, 9.500 MB into copies mapped in \
                 the card's memory",
                "  submissions: preparing 60.000 ms, waiting for the card 11.000 ms",
            ]
        );
    }
}
