//! What our threads are waiting for when the title stops making frames.
//!
//! Each thread that waits at one of our locks or conditions notes what it
//! waits for in a slot of its own ([`doing`]: a word, an address or number,
//! and since when), and puts back what it noted before when the wait ends.
//! The noting is a few atomic stores, made only where a thread is about to
//! block (a lock found held, a condition waited on), so it costs nothing
//! on the paths that do not wait.
//!
//! A thread of ours ([`start`]) looks at the frame count once a second.
//! When no frame has begun for `LARP_STALL_S` seconds (20 by default; 0
//! turns it off) it says, once per stall, every slot that is not idle: the
//! thread (its id and name), what it waits for, where, and for how long;
//! and the state of the locks it can look at without waiting (the guards'
//! and the journal's: held or free, and the thread that last took each).
//! One run stopped for 4 min 30 s with nothing said; this says who waits for
//! whom.
//!
//! The same thread says a hitch: a frame that begins `LARP_HITCH_MS`
//! milliseconds or longer after the one before (500 by default; 0 turns it
//! off; off with the stalls). While the frame stands it says each thread's
//! wait as for a stall, and when the frame begins, how long it took and the
//! run's hitches so far by what the longest wait was for ([`Hitches`]): a
//! frame that stood for a pipeline, for texture uploads, for the card, or
//! for nothing of ours.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

/// What a thread is doing, as noted in its slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub(crate) enum Doing {
    /// Nothing noted (running, or never waited).
    Nothing = 0,
    /// A kept thread with nothing to do (`crate::shadow`'s wide refresh).
    Idle,
    /// Waiting for the guards' lock (`crate::watch`).
    GuardsLock,
    /// Waiting for the write-watch journal's lock.
    JournalLock,
    /// Waiting to read title memory in place while the runtime changes its
    /// mapping (argument: the address).
    ReadingWait,
    /// The runtime waiting to change title memory's mapping until reads in
    /// place end (argument: the address).
    ChangeWait,
    /// Our handler of a write to a guarded block (argument: the address).
    Handler,
    /// Waiting for the card (a fence).
    CardWait,
    /// Waiting for the line of submissions sent ahead to move (a flight
    /// landed, joined, or the relay moved).
    LineWait,
    /// Waiting for the other threads' jobs of a wide refresh.
    WideWait,
    /// Waiting for a pipeline another thread makes.
    PipelineWait,
    /// Making a pipeline on this thread (a draw or dispatch waits for it).
    PipelineMake,
    /// A submission reading and detiling the texture uploads the texture
    /// thread has not reached (argument: how many).
    TextureRead,
    /// Waiting for a submission to take the buffer uploads that wait, which
    /// are over their bound (argument: the bytes to add).
    UploadRoom,
    /// Having the upscaler's or the frame generator's feature made by its
    /// library (argument: 0 the upscaler's, 1 the frame generator's): the
    /// library's call returns when the feature is there, seconds at world
    /// entry in the runs that had a hitch there with no wait of ours noted.
    FeatureMake,
    /// Asleep until the frame clock's next tick, as the title asked
    /// (`crate::frame::wait`; argument: the event kind). Paced, not a wait
    /// for anything: [`Doing::paced`].
    FrameWait,
    /// In the driver's sleep before a game tick (`crate::reflex`). Paced.
    ReflexSleep,
    /// In the swap chain's `Present` (argument: 0 the title's thread with
    /// the title's frame, 1 a thread of frame generation with a picture of
    /// its own).
    SwapPresent,
    /// The title's present waiting for the lock it shares with the thread
    /// that shows frame generation's pictures (`crate::dlssfg`).
    PresentLock,
    /// In the upscaler's library, recording its work into a title list
    /// (argument: 0 DLSS, 1 FSR).
    UpscalerCall,
    /// The title's present inside frame generation, with the lock held:
    /// recording, the generator's library, its submission (`crate::dlssfg`;
    /// argument: how many pictures are generated to each frame).
    Generation,
    /// A title thread waiting for its storage queue's running reads to end
    /// or for room in it (`larp-hle`'s DirectStorage; argument: the queue).
    StorageWait,
}

/// How many [`Doing`] there are.
const KINDS: usize = 22;

impl Doing {
    fn from(n: u32) -> Doing {
        const ALL: [Doing; KINDS] = [
            Doing::Nothing,
            Doing::Idle,
            Doing::GuardsLock,
            Doing::JournalLock,
            Doing::ReadingWait,
            Doing::ChangeWait,
            Doing::Handler,
            Doing::CardWait,
            Doing::LineWait,
            Doing::WideWait,
            Doing::PipelineWait,
            Doing::PipelineMake,
            Doing::TextureRead,
            Doing::UploadRoom,
            Doing::FeatureMake,
            Doing::FrameWait,
            Doing::ReflexSleep,
            Doing::SwapPresent,
            Doing::PresentLock,
            Doing::UpscalerCall,
            Doing::Generation,
            Doing::StorageWait,
        ];
        ALL.get(n as usize).copied().unwrap_or(Doing::Nothing)
    }

    /// A sleep the title or the driver asked for, each frame: said where a
    /// thread is, and never what a hitch stood for ([`longest`]).
    fn paced(self) -> bool {
        matches!(self, Doing::FrameWait | Doing::ReflexSleep)
    }
}

/// Threads with a slot at most; later ones note nothing.
const SLOTS: usize = 256;

/// A cache line of its own: only its thread writes it, and a slot shared
/// a line with two others before (each store of one thread took the line
/// from the others).
#[repr(align(64))]
struct Slot {
    /// The thread's id (0: free).
    thread: AtomicU32,
    what: AtomicU32,
    arg: AtomicU64,
    /// Milliseconds since the process's clock began, as [`COARSE`] had it.
    since: AtomicU64,
    /// Notes made ([`doing`]) and locks taken ([`took`]) by the thread
    /// (diagnostics; only the thread itself counts, with a plain store).
    #[cfg(feature = "diagnostics")]
    counts: [AtomicU64; 2],
}

static SLOT: [Slot; SLOTS] = [const {
    Slot {
        thread: AtomicU32::new(0),
        what: AtomicU32::new(0),
        arg: AtomicU64::new(0),
        since: AtomicU64::new(0),
        #[cfg(feature = "diagnostics")]
        counts: [const { AtomicU64::new(0) }; 2],
    }
}; SLOTS];

/// The process's clock in milliseconds ([`now_ms`]) as the thread that
/// watches for stalls last read it (every 100 ms): what a note stores,
/// with no clock read of its own. One run: 8,346 notes and 26,239 locks
/// taken a frame, each with a read of the clock.
static COARSE: AtomicU64 = AtomicU64::new(0);

/// [`COARSE`], or the clock itself while nothing keeps it (the watching
/// thread not started, or `LARP_STALL_S=0`).
fn coarse() -> u64 {
    match COARSE.load(Relaxed) {
        0 => now_ms(),
        at => at,
    }
}
static TAKEN: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// This thread's slot (`u32::MAX`: none yet; `SLOTS`: none left).
    static MINE: std::cell::Cell<u32> = const { std::cell::Cell::new(u32::MAX) };
}

fn now_ms() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

fn slot() -> Option<&'static Slot> {
    let i = MINE.try_with(|m| {
        if m.get() == u32::MAX {
            let i = TAKEN.fetch_add(1, Relaxed).min(SLOTS as u32);
            if (i as usize) < SLOTS {
                SLOT[i as usize].thread.store(thread_id(), Relaxed);
            }
            m.set(i);
        }
        m.get()
    });
    i.ok().and_then(|i| SLOT.get(i as usize))
}

/// What [`doing`] returns: puts the slot back as it was when dropped.
pub(crate) struct Noted {
    before: Option<(u32, u64, u64)>,
    /// The profiler's zone of it (`larp_tracy`).
    #[allow(dead_code)]
    zone: larp_tracy::Zone,
}

/// The profiler's zone of `what`.
fn zone(what: Doing) -> larp_tracy::Zone {
    use larp_tracy::location as at;
    if !larp_tracy::connected() {
        return larp_tracy::Zone::off();
    }
    larp_tracy::Zone::at(match what {
        Doing::Nothing => return larp_tracy::Zone::off(),
        Doing::Idle => at!("idle"),
        Doing::GuardsLock => at!("wait: the guards' lock"),
        Doing::JournalLock => at!("wait: the write-watch journal's lock"),
        Doing::ReadingWait => at!("wait: reading in place while the mapping changes"),
        Doing::ChangeWait => at!("wait: a mapping change until reads in place end"),
        Doing::Handler => at!("guard fault: a write to a guarded block"),
        Doing::CardWait => at!("wait: the card (a fence)"),
        Doing::LineWait => at!("wait: the line of flights"),
        Doing::WideWait => at!("wait: the other threads' refresh jobs"),
        Doing::PipelineWait => at!("pipeline: wait for another thread's"),
        Doing::PipelineMake => at!("pipeline: make here"),
        Doing::TextureRead => at!("textures: a submission reads its uploads"),
        Doing::UploadRoom => at!("wait: room for buffer uploads"),
        Doing::FeatureMake => at!("upscaler or frame generation: the library makes the feature"),
        // Places that have zones of their own, or none by choice.
        Doing::FrameWait
        | Doing::ReflexSleep
        | Doing::SwapPresent
        | Doing::PresentLock
        | Doing::UpscalerCall
        | Doing::Generation
        | Doing::StorageWait => return larp_tracy::Zone::off(),
    })
}

impl Drop for Noted {
    fn drop(&mut self) {
        if let (Some((what, arg, since)), Some(s)) = (self.before, slot()) {
            s.what.store(what, Relaxed);
            s.arg.store(arg, Relaxed);
            s.since.store(since, Relaxed);
        }
    }
}

/// Notes in this thread's slot that it is doing `what` (at `arg`) until
/// what this returns is dropped: plain stores into the thread's own cache
/// line, the time from [`COARSE`].
pub(crate) fn doing(what: Doing, arg: u64) -> Noted {
    let zone = zone(what);
    let Some(s) = slot() else {
        return Noted { before: None, zone };
    };
    #[cfg(feature = "diagnostics")]
    s.counts[0].store(s.counts[0].load(Relaxed) + 1, Relaxed);
    let before = (s.what.load(Relaxed), s.arg.load(Relaxed), s.since.load(Relaxed));
    s.arg.store(arg, Relaxed);
    s.since.store(coarse(), Relaxed);
    s.what.store(what as u32, Relaxed);
    Noted { before: Some(before), zone }
}

/// Diagnostics: notes made ([`doing`]) and locks taken ([`took`]) since
/// the last call, all threads: summed from the slots.
#[cfg(feature = "diagnostics")]
pub(crate) fn notes() -> [u64; 2] {
    static LAST: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
    let taken = (TAKEN.load(Relaxed) as usize).min(SLOTS);
    std::array::from_fn(|i| {
        let all: u64 = SLOT[..taken].iter().map(|s| s.counts[i].load(Relaxed)).sum();
        all.saturating_sub(LAST[i].swap(all, Relaxed))
    })
}

/// The thread that last took a lock of [`crate::watch`] (0 the guards', 1
/// the journal's), and when ([`COARSE`]).
pub(crate) static TAKER: [[AtomicU64; 2]; 2] = [const { [const { AtomicU64::new(0) }; 2] }; 2];

/// This thread took lock `which` of [`TAKER`]. Stored only where it
/// changes: a thread that takes the lock again and again within the same
/// tenth of a second reads the line and leaves it shared.
pub(crate) fn took(which: usize) {
    #[cfg(feature = "diagnostics")]
    if let Some(s) = slot() {
        s.counts[1].store(s.counts[1].load(Relaxed) + 1, Relaxed);
    }
    let (thread, at) = (u64::from(thread_id()), coarse());
    if TAKER[which][0].load(Relaxed) != thread {
        TAKER[which][0].store(thread, Relaxed);
    }
    if TAKER[which][1].load(Relaxed) != at {
        TAKER[which][1].store(at, Relaxed);
    }
}

/// The seconds without a new frame after which the stall is said
/// (`LARP_STALL_S`, 20 by default; 0: never).
fn after_s() -> u64 {
    static S: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *S.get_or_init(|| parse_stall_s(std::env::var("LARP_STALL_S").ok().as_deref()))
}

/// `LARP_STALL_S`'s value in seconds, 20 when unset or not a number.
/// Trimmed like the other env numbers: `set LARP_STALL_S=0 && ...` in
/// cmd keeps the space, and a padded `0` must still turn the watcher off.
fn parse_stall_s(value: Option<&str>) -> u64 {
    value.and_then(|v| v.trim().parse().ok()).unwrap_or(20)
}

#[cfg(test)]
mod tests {
    use super::{Doing, KINDS, Wait, longest, parse_stall_s, thread_line, threads_wanted};

    #[test]
    fn every_kind_is_read_back_from_its_number() {
        for n in 0..KINDS as u32 {
            assert_eq!(Doing::from(n) as u32, n);
        }
        assert_eq!(Doing::from(KINDS as u32), Doing::Nothing);
        assert_eq!(Doing::StorageWait as usize, KINDS - 1);
    }

    #[test]
    fn a_paced_sleep_is_no_hitch_s_cause() {
        let wait = |what, ms| Wait { what, thread: 1, arg: 0, ms };
        assert_eq!(longest(&[wait(Doing::FrameWait, 90)]), (Doing::Nothing, 0));
        assert_eq!(
            longest(&[wait(Doing::FrameWait, 90), wait(Doing::SwapPresent, 40), wait(Doing::ReflexSleep, 70)]),
            (Doing::SwapPresent, 40)
        );
    }

    #[test]
    fn a_thread_s_line_names_its_role_its_note_and_its_frames() {
        let frames = ["ntdll.dll+0x9f8a4".to_owned(), "larp.exe+0x41c2d0".to_owned(), "larp-image-b99f.dll+0x2215eca".to_owned()];
        assert_eq!(
            thread_line(596, "", 2 | 4, Some((Doing::SwapPresent, 0, 5100)), &frames),
            "thread 596 \"\" (the title's render, presenting): SwapPresent at 0x0 for 5100 ms; at ntdll.dll+0x9f8a4 < \
             larp.exe+0x41c2d0 < larp-image-b99f.dll+0x2215eca"
        );
        assert_eq!(thread_line(7, "dstorage 2", 0, None, &[]), "thread 7 \"dstorage 2\": nothing noted; stack not read");
    }

    /// A note inside another shows while it lasts and gives the slot back
    /// as it was: what [`super::say_threads`] reads for each thread.
    #[test]
    fn a_note_within_a_note_puts_the_outer_one_back() {
        let mine = || {
            let me = super::thread_id();
            super::waits().0.into_iter().find(|w| w.thread == me).map(|w| (w.what, w.arg))
        };
        assert_eq!(mine(), None);
        let outer = super::doing(Doing::Generation, 1);
        assert_eq!(mine(), Some((Doing::Generation, 1)));
        {
            let _inner = super::doing(Doing::SwapPresent, 0);
            assert_eq!(mine(), Some((Doing::SwapPresent, 0)));
        }
        assert_eq!(mine(), Some((Doing::Generation, 1)));
        drop(outer);
        assert_eq!(mine(), None);
    }

    #[test]
    fn the_threads_switch_is_on_unless_zero_or_off() {
        assert!(threads_wanted(None));
        assert!(threads_wanted(Some("1")));
        assert!(!threads_wanted(Some(" 0 ")));
        assert!(!threads_wanted(Some("off")));
    }

    #[test]
    fn parse_stall_s_reads_a_padded_number_and_defaults_to_20() {
        assert_eq!(parse_stall_s(None), 20);
        assert_eq!(parse_stall_s(Some("30")), 30);
        assert_eq!(parse_stall_s(Some(" 30 ")), 30);
        assert_eq!(parse_stall_s(Some("0 ")), 0); // padded 0 still disables: start() checks == 0
        assert_eq!(parse_stall_s(Some("soon")), 20);
        assert_eq!(parse_stall_s(Some("-1")), 20);
    }
}

/// The milliseconds without a new frame from which that is said as a hitch
/// (`LARP_HITCH_MS`, 500 by default; 0: never). The thread that watches
/// looks every tenth of a second: a hitch's time is to that.
fn hitch_ms() -> u64 {
    static MS: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MS.get_or_init(|| std::env::var("LARP_HITCH_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(500))
}

/// The hitches whose waits are said, thread by thread; every one is
/// counted and has its line when it ends.
const HITCHES_SAID: u64 = 500;

/// The run's hitches: the frames that began [`hitch_ms`] or longer after
/// the one before.
#[derive(Default)]
struct Hitches {
    count: u64,
    ms: u64,
    /// The milliseconds by what the longest wait of ours was for while
    /// the hitch stood (by [`Doing`]; `Nothing`: no thread of ours noted a
    /// wait, so the title waits on its own or works).
    by: [u64; KINDS],
}

impl Hitches {
    /// No frame has begun for `stood_ms` since `frame`: says what each
    /// thread of ours waits for; what the longest of those waits is for,
    /// and its milliseconds.
    fn begins(&self, frame: u64, stood_ms: u64) -> (Doing, u64) {
        let (waits, idle) = waits();
        if self.count < HITCHES_SAID {
            tracing::info!(
                "hitch: no frame begun for {stood_ms} ms (after frame {frame}); {}; {} threads of ours noted a wait \
                 ({idle} more idle)",
                crate::host::submitting_now(),
                waits.len()
            );
            for wait in &waits {
                tracing::info!("  hitch: {wait}");
            }
        }
        longest(&waits)
    }

    /// The frame began, `ms` after the one before; `cause` is what the
    /// longest wait noted while it stood was for, of `waited` ms. Says the run's count so far, so that the
    /// last such line of a log is the run's.
    fn ends(&mut self, cause: Doing, waited: u64, ms: u64) {
        self.count += 1;
        self.ms += ms;
        self.by[cause as usize] += ms;
        let name = |kind: usize| match Doing::from(kind as u32) {
            Doing::Nothing => "no wait of ours".to_owned(),
            what => format!("{what:?}"),
        };
        let mut by: Vec<(usize, u64)> = self.by.iter().copied().enumerate().filter(|&(_, ms)| ms != 0).collect();
        by.sort_unstable_by_key(|&(_, ms)| std::cmp::Reverse(ms));
        let by: Vec<String> = by.iter().map(|&(kind, ms)| format!("{} {:.1} s", name(kind), ms as f64 / 1e3)).collect();
        tracing::info!(
            "hitch: a frame began after {ms} ms, longest wait of ours for {} ({waited} ms of it seen); this run: {} \
             hitches, {:.1} s, by longest wait: {}",
            name(cause as usize),
            self.count,
            self.ms as f64 / 1e3,
            by.join(", ")
        );
    }
}

/// What the longest of `waits` is for, and its milliseconds.
fn longest(waits: &[Wait]) -> (Doing, u64) {
    waits.iter().filter(|w| !w.what.paced()).max_by_key(|w| w.ms).map_or((Doing::Nothing, 0), |w| (w.what, w.ms))
}

/// Starts the thread that watches for stalls and hitches, once.
pub(crate) fn start() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    if after_s() == 0 {
        return;
    }
    ONCE.call_once(|| {
        COARSE.store(now_ms(), Relaxed);
        let _ = std::thread::Builder::new().name("larp-stall".into()).spawn(|| {
            let mut frame = crate::frame::current();
            let mut since = std::time::Instant::now();
            // Said at the time, and once more at three times it (what
            // moved between the two tells a slow wait from a stuck one).
            let mut said = 0;
            // Whether this stall's threads were said at [`THREADS_AFTER_S`].
            let mut placed = false;
            let mut hitches = Hitches::default();
            // What the longest wait noted while the hitch in hand stands is
            // for, and its milliseconds: as it was when the hitch was said,
            // and as each look since found it (a wait that began after the
            // hitch was said was in no line: one run's hitches at world
            // entry, 2.2 to 2.6 s each, had "no wait of ours").
            let mut hitch: Option<(Doing, u64)> = None;
            loop {
                std::thread::sleep(std::time::Duration::from_millis(100));
                COARSE.store(now_ms(), Relaxed);
                crate::host::tick();
                let now = crate::frame::current();
                if now != frame {
                    if let Some((cause, waited)) = hitch.take() {
                        hitches.ends(cause, waited, since.elapsed().as_millis() as u64);
                    }
                    (frame, since, said) = (now, std::time::Instant::now(), 0);
                    placed = false;
                    continue;
                }
                let stood_ms = since.elapsed().as_millis() as u64;
                match &mut hitch {
                    None if hitch_ms() != 0 && stood_ms >= hitch_ms() => hitch = Some(hitches.begins(frame, stood_ms)),
                    None => {}
                    Some(most) => {
                        let now = longest(&waits().0);
                        if now.1 > most.1 {
                            *most = now;
                        }
                    }
                }
                let s = since.elapsed().as_secs();
                if !placed && s >= THREADS_AFTER_S.min(after_s()) && s < after_s() {
                    placed = true;
                    say_threads(&format!("no frame begun for {s} s (frame {frame})"));
                }
                if (said == 0 && s >= after_s()) || (said == 1 && s >= 3 * after_s()) {
                    said += 1;
                    say(&format!("no frame begun for {s} s (frame {frame})"));
                    if said == 1 {
                        say_threads(&format!("no frame begun for {s} s (frame {frame})"));
                    }
                    if said == 2 {
                        stacks("still no frame");
                    }
                }
            }
        });
    });
}

/// The seconds without a new frame after which every thread's place is said
/// ([`say_threads`]), and once more with the stall's own report at
/// `LARP_STALL_S`: the title's watchdog ends a run 30 s after its last
/// frame, before the stacks of the stall's second report (60 s) ever came
/// out (one run: 20 s with no frame, no wait of ours noted, and the kill).
const THREADS_AFTER_S: u64 = 5;

/// The times in a run that [`say_threads`] says its lines: a title that
/// loads for long stretches without a frame is not a stall each time.
const THREADS_SAID: u32 = 8;

/// Whether every thread's place is said during a stall
/// (`LARP_STALL_THREADS`, on unless `0` or `off`).
fn threads_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| threads_wanted(std::env::var("LARP_STALL_THREADS").ok().as_deref()))
}

/// `LARP_STALL_THREADS`'s value: on unless `0` or `off`.
fn threads_wanted(value: Option<&str>) -> bool {
    !matches!(value.map(str::trim), Some("0" | "off"))
}

/// What reads where every other thread is (`larp_loader::threads_now`,
/// [`threads_with`]): id, name, innermost frames as `module+rva`.
type ThreadsNow = fn(usize) -> Vec<(u32, String, Vec<String>)>;
static THREADS: std::sync::OnceLock<ThreadsNow> = std::sync::OnceLock::new();

/// Keeps `read` for [`say_threads`].
pub(crate) fn threads_with(read: ThreadsNow) {
    let _ = THREADS.set(read);
}

/// What other parts say of themselves during a stall, a line each
/// ([`note_with`]). They must not wait for a lock: a stalled thread may
/// hold it.
static NOTES: std::sync::Mutex<Vec<fn() -> String>> = std::sync::Mutex::new(Vec::new());

/// Keeps `note` for the stall's reports.
pub(crate) fn note_with(note: fn() -> String) {
    NOTES.lock().unwrap_or_else(|e| e.into_inner()).push(note);
}

/// The frames of a thread's stack that are said.
const FRAMES_SAID: usize = 20;

/// One thread's line of [`say_threads`]: what it is to the frame (`roles`,
/// bits of `crate::framecosts::Role`), the wait or place it noted, and its
/// stack from the innermost frame out.
fn thread_line(id: u32, name: &str, roles: u32, noted: Option<(Doing, u64, u64)>, frames: &[String]) -> String {
    let mut line = format!("thread {id} \"{name}\"");
    let roles: Vec<&str> = [(1, "update"), (2, "render"), (4, "presenting")]
        .iter()
        .filter(|(bit, _)| roles & bit != 0)
        .map(|&(_, role)| role)
        .collect();
    if !roles.is_empty() {
        line += &format!(" (the title's {})", roles.join(", "));
    }
    match noted {
        Some((what, arg, ms)) => line += &format!(": {what:?} at {arg:#x} for {ms} ms"),
        None => line += ": nothing noted",
    }
    if frames.is_empty() {
        line += "; stack not read";
    } else {
        line += &format!("; at {}", frames.join(" < "));
    }
    line
}

/// Says where every thread of the process is, under `why`: for each, what
/// it noted in its slot (idle ones too) and its innermost frames as
/// `module+rva`, so that a stall with no wait of ours noted still names
/// the call each title thread is in, ours, the host's or its own. Only
/// during a stall, [`THREADS_SAID`] times a run at most.
fn say_threads(why: &str) {
    static SAID: AtomicU32 = AtomicU32::new(0);
    if !threads_on() {
        return;
    }
    let Some(read) = THREADS.get() else { return };
    if SAID.fetch_add(1, Relaxed) >= THREADS_SAID {
        return;
    }
    let now = now_ms();
    let taken = (TAKEN.load(Relaxed) as usize).min(SLOTS);
    let noted = |id: u32| {
        SLOT[..taken].iter().find(|s| s.thread.load(Relaxed) == id).and_then(|s| {
            match Doing::from(s.what.load(Relaxed)) {
                Doing::Nothing => None,
                what => Some((what, s.arg.load(Relaxed), now.saturating_sub(s.since.load(Relaxed)))),
            }
        })
    };
    let mut lines = vec![format!("stall: {why}; {}; where every thread is:", crate::host::submitting_now())];
    let notes: Vec<fn() -> String> = NOTES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    lines.extend(notes.iter().map(|note| format!("  stall: {}", note())));
    let threads = read(FRAMES_SAID);
    lines.extend(threads.iter().map(|(id, name, frames)| {
        format!("  stall: {}", thread_line(*id, name, crate::framecosts::roles_of(*id), noted(*id), frames))
    }));
    if let Some(dir) = std::env::var_os("LARP_DATA_DIR") {
        use std::io::Write;
        if let Ok(mut file) =
            std::fs::OpenOptions::new().create(true).append(true).open(std::path::Path::new(&dir).join("stalls.log"))
        {
            for line in &lines {
                let _ = writeln!(file, "{line}");
            }
        }
    }
    for line in &lines {
        tracing::warn!("{line}");
    }
}

/// What prints every thread's stack (`larp_loader::dump_stacks`,
/// [`stacks_with`]).
static STACKS: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// Keeps `dump` for [`stacks`].
pub(crate) fn stacks_with(dump: fn()) {
    let _ = STACKS.set(dump);
}

/// Every thread's stack, once per run: where each thread waits during a
/// stall (at a lock of ours, the title's, or in the system). At the second
/// report of a stall, three times `LARP_STALL_S` without a frame: a
/// title that has stopped for good says nothing else, and no debugger
/// attaches from outside under Proton. `LARP_STACKS` (diagnostics
/// builds) prints them at set times instead.
fn stacks(why: &str) {
    static DONE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let Some(dump) = STACKS.get() else { return };
    if DONE.swap(true, Relaxed) {
        return;
    }
    tracing::warn!("stall: {why}; every thread's stack follows (said once)");
    dump();
}

/// The name a thread was given (`SetThreadDescription`), if any.
fn name_of(thread: u32) -> String {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{GetThreadDescription, OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
    // SAFETY: a handle opened and closed here; the description is the
    // system's string, freed with `LocalFree`.
    unsafe {
        let handle = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, thread);
        if handle.is_null() {
            return String::new();
        }
        let mut text: *mut u16 = std::ptr::null_mut();
        let ok = GetThreadDescription(handle, &mut text) >= 0 && !text.is_null();
        let mut name = String::new();
        if ok {
            let mut n = 0;
            while *text.add(n) != 0 && n < 256 {
                n += 1;
            }
            name = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
            windows_sys::Win32::Foundation::LocalFree(text.cast());
        }
        CloseHandle(handle);
        name
    }
}

/// A wait noted in a slot: what for, by which thread, and for how many
/// milliseconds (to a tenth of a second: [`COARSE`]).
struct Wait {
    what: Doing,
    thread: u32,
    arg: u64,
    ms: u64,
}

impl std::fmt::Display for Wait {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Wait { what, thread, arg, ms } = self;
        write!(f, "thread {thread} \"{}\": {what:?} at {arg:#x} for {ms} ms", name_of(*thread))
    }
}

/// Every wait noted now, and how many threads are idle.
fn waits() -> (Vec<Wait>, usize) {
    let now = now_ms();
    let taken = (TAKEN.load(Relaxed) as usize).min(SLOTS);
    let mut waits = Vec::new();
    let mut idle = 0;
    for s in &SLOT[..taken] {
        match Doing::from(s.what.load(Relaxed)) {
            Doing::Nothing => {}
            Doing::Idle => idle += 1,
            what => waits.push(Wait {
                what,
                thread: s.thread.load(Relaxed),
                arg: s.arg.load(Relaxed),
                ms: now.saturating_sub(s.since.load(Relaxed)),
            }),
        }
    }
    (waits, idle)
}

/// Says what every thread with a slot is waiting for, and the locks'
/// state, under `why`.
pub(crate) fn say(why: &str) {
    let now = now_ms();
    let (waits, idle) = waits();
    let lines: Vec<String> = waits.iter().map(Wait::to_string).collect();
    // What waiting queues hold: a title thread may wait for a fence whose
    // signal a queue holds behind a wait (`crate::queue::held_report`).
    let queues = crate::queue::held_report();
    let locks = crate::watch::locks_state();
    let taker = |w: usize| {
        let (t, at) = (TAKER[w][0].load(Relaxed), TAKER[w][1].load(Relaxed));
        format!("last taken by thread {t} \"{}\" {} ms ago", name_of(t as u32), now.saturating_sub(at))
    };
    let head = format!(
        "stall: {why}; {}; {} threads of ours noted a wait ({idle} more idle); guards' lock {} ({}), journal's {} ({}); {}",
        crate::host::submitting_now(),
        lines.len(),
        if locks.0 { "held" } else { "free" },
        taker(0),
        if locks.1 { "held" } else { "free" },
        taker(1),
        locks.2
    );
    // Into a file of its own first (`stalls.log` in `LARP_DATA_DIR`):
    // if what stopped the title is the log itself (a writer that no
    // longer reads the output), the lines below never come out.
    if let Some(dir) = std::env::var_os("LARP_DATA_DIR") {
        use std::io::Write;
        if let Ok(mut file) =
            std::fs::OpenOptions::new().create(true).append(true).open(std::path::Path::new(&dir).join("stalls.log"))
        {
            let _ = writeln!(file, "{head}");
            for line in lines.iter().chain(&queues) {
                let _ = writeln!(file, "  {line}");
            }
        }
    }
    tracing::warn!("{head}");
    for line in lines.iter().chain(&queues) {
        tracing::warn!("  stall: {line}");
    }
}
