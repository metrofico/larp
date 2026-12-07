//! Where the time between two presents goes, in every build.
//!
//! The frame line says how long a frame takes and what the submissions'
//! preparing and their waits for the card are of it. What it leaves out is
//! most of a slow frame: how long the title's threads are inside the
//! layer's calls and how long in their own code, how long the presenting
//! thread sleeps for the frame event or stands in the swap chain's
//! `Present`, and whether the card had work at all. A diagnostics build
//! says much of it (`crate::copystat`), and `LARP_CARD_TIMES` the card's
//! time by what ran with the title's calls (`crate::cardzones`,
//! `crate::framewaits`); the first is another build, the second changes
//! where lists take timestamps. Here, said with the frame line ([`Costs`]):
//!
//! - what has a count already, taken as it stands at each present: the
//!   submissions' preparing, title memory's copies, the wait for the card
//!   and the copying back (`crate::host`), the time the card had nothing
//!   of ours queued (its clock, which the F9 panel's busy share is of),
//!   the draws, the writes the guards took (`crate::runcopies`);
//! - what comes a few times a frame, timed in every frame: the title's
//!   `ExecuteCommandLists`, its queue signals and waits, its present, the
//!   swap chain's `Present` (the title's and frame generation's), the sleep
//!   for a frame event (`crate::frame`: what holds the title to its frame
//!   interval), the game tick and the driver's sleep before it
//!   (`crate::reflex`);
//! - the processor time of the process and of each thread that has called
//!   the layer, read at each present (`GetProcessTimes`, `GetThreadTimes`:
//!   the system's accounting, whose step may be as coarse as its clock
//!   interrupt, so a figure is one of many frames, not of one);
//! - the title's other calls, which come tens of thousands of times a
//!   frame (every list method is a call, `crate::list`): timed in one frame
//!   in [`DEFAULT_EVERY`] only ([`enter`]). Two reads of the clock around
//!   each bind were 4% of the recording threads' samples in one run
//!   (`crate::host`'s coarse clock), so the other frames pay one load of a
//!   flag per call.
//!
//! "Inside the layer" is bounded by the D3D12.X calls bracketed here: the
//! list methods, the view, resource and pipeline creations, the queue's
//! and fence's calls, the upscaler's dispatch. Left out, and so counted
//! with the title's own code: the runtime's calls of `larp-hle` (files,
//! memory mapping, waits, input, audio), the guards' handler of the
//! title's writes to watched memory (its count and time are said apart),
//! the device's and adapter's queries, and what the detours of
//! `apps/larp` do around the title's functions.
//!
//! A frame is the time from one present's return to the next, and what
//! any thread did in that time is that frame's: the title records the next
//! frame while this one is submitted, so the sums are of an interval, not
//! of one picture's work. A call is counted where it returns.
//!
//! `LARP_FRAME_COSTS`: `0` or `off` times nothing and says no line; `all`
//! times the calls of every frame; a number from 2 on, of one frame in
//! that many.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// One frame in this many has the title's frequent calls timed.
const DEFAULT_EVERY: u32 = 8;

/// A frame of this many microseconds or longer is summed apart as well.
const SLOW_US: u64 = 50_000;

/// `LARP_FRAME_COSTS` as a count: 0 nothing is timed, 1 every frame's
/// calls are, n those of one frame in n.
fn every_of(value: Option<&str>) -> u32 {
    match value.map(str::trim) {
        Some(v) if v == "0" || v.eq_ignore_ascii_case("off") => 0,
        Some(v) if v.eq_ignore_ascii_case("all") => 1,
        Some(v) => v.parse().ok().filter(|&n| n >= 2).unwrap_or(DEFAULT_EVERY),
        None => DEFAULT_EVERY,
    }
}

fn every() -> u32 {
    static EVERY: OnceLock<u32> = OnceLock::new();
    *EVERY.get_or_init(|| every_of(std::env::var("LARP_FRAME_COSTS").ok().as_deref()))
}

/// Whether anything is timed and the lines are said.
#[inline]
pub(crate) fn on() -> bool {
    every() != 0
}

/// A call of the title's into the layer, by kind.
#[derive(Clone, Copy)]
#[repr(usize)]
pub(crate) enum In {
    /// A queue's `ExecuteCommandLists`. Timed in every frame, as the next.
    Execute,
    /// A queue's `Signal` and `Wait`, a fence's signal and event.
    Sync,
    /// The list methods that set draw state, draw and dispatch
    /// (`crate::list::with_state`). Timed in the frames [`TIMED`] says, as
    /// those below.
    Draws,
    /// The other list methods: reset, close, barriers, copies, clears,
    /// queries, indirect executions, bottom-of-pipe writes and waits.
    Lists,
    /// Views and samplers made and copied (`crate::descriptor`).
    Views,
    /// Heaps and resources made, mapped and released (`crate::resource`).
    Resources,
    /// Pipelines made and released (`crate::pipeline`). A draw's ask for
    /// its host pipeline is in the draw.
    Pipelines,
    /// The upscaler's dispatch in a title list (`crate::dlss`).
    Upscaler,
}
const GROUPS: usize = In::Upscaler as usize + 1;
/// The first of the groups timed in some frames only.
const FREQUENT: usize = In::Draws as usize;

/// What a thread is to the title's frame, as bits of [`Slot::roles`].
#[derive(Clone, Copy)]
#[repr(u32)]
pub(crate) enum Role {
    /// It runs the game tick.
    Update = 1,
    /// It posts the frames' token items: the render thread.
    Render = 2,
    /// It presents.
    Presenting = 4,
}

/// Threads with a slot at most; later ones are not counted.
const SLOTS: usize = 256;

/// A thread's sums, on cache lines of its own: only the thread writes
/// them (a load and a store, no locked add), the presenting thread reads.
/// They only grow, across the threads that have the slot one after another.
#[repr(align(64))]
struct Slot {
    /// The thread's id (0: free), and how many threads have had the slot.
    thread: AtomicU32,
    claims: AtomicU32,
    roles: AtomicU32,
    /// Per [`In`]: nanoseconds inside, calls.
    ns: [AtomicU64; GROUPS],
    calls: [AtomicU64; GROUPS],
}

static SLOT: [Slot; SLOTS] = [const {
    Slot {
        thread: AtomicU32::new(0),
        claims: AtomicU32::new(0),
        roles: AtomicU32::new(0),
        ns: [const { AtomicU64::new(0) }; GROUPS],
        calls: [const { AtomicU64::new(0) }; GROUPS],
    }
}; SLOTS];

/// One more than the highest slot ever taken.
static HIGHEST: AtomicU32 = AtomicU32::new(0);

/// Whether the frequent calls are timed now: set for a whole frame at its
/// present ([`Costs::frame`]).
static TIMED: AtomicBool = AtomicBool::new(false);

const UNASKED: u32 = u32::MAX;

/// This thread's slot ([`UNASKED`]: none yet; [`SLOTS`]: none left), and
/// whether it is inside a timed call: a call made inside another counts
/// with the outer one.
struct Mine {
    slot: Cell<u32>,
    inside: Cell<bool>,
}

impl Drop for Mine {
    /// The thread ends: its slot is free for another.
    fn drop(&mut self) {
        if let Some(slot) = SLOT.get(self.slot.get() as usize) {
            slot.roles.store(0, Relaxed);
            slot.thread.store(0, Relaxed);
        }
    }
}

thread_local! {
    static MINE: Mine = const { Mine { slot: Cell::new(UNASKED), inside: Cell::new(false) } };
}

fn thread_id() -> u32 {
    // SAFETY: a plain query.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

fn slot(mine: &Mine) -> Option<&'static Slot> {
    match mine.slot.get() {
        UNASKED => claim(mine),
        at => SLOT.get(at as usize),
    }
}

#[cold]
fn claim(mine: &Mine) -> Option<&'static Slot> {
    let id = thread_id();
    for (at, slot) in SLOT.iter().enumerate() {
        if slot.thread.load(Relaxed) == 0 && slot.thread.compare_exchange(0, id, Relaxed, Relaxed).is_ok() {
            slot.claims.fetch_add(1, Relaxed);
            HIGHEST.fetch_max(at as u32 + 1, Relaxed);
            mine.slot.set(at as u32);
            return Some(slot);
        }
    }
    mine.slot.set(SLOTS as u32);
    None
}

/// A call being timed ([`enter`]).
pub(crate) struct Inside(Option<(In, Instant)>);

/// The title made a call of kind `what` on this thread: timed, in the
/// frames whose calls are, until what this returns is dropped.
#[inline]
pub(crate) fn enter(what: In) -> Inside {
    if !TIMED.load(Relaxed) {
        return Inside(None);
    }
    begin(what)
}

/// [`enter`] for a call that comes a few times a frame: timed in every
/// frame.
#[inline]
pub(crate) fn enter_always(what: In) -> Inside {
    if !on() {
        return Inside(None);
    }
    begin(what)
}

fn begin(what: In) -> Inside {
    let outer = MINE.try_with(|mine| !mine.inside.replace(true)).unwrap_or(false);
    Inside(outer.then(|| (what, Instant::now())))
}

impl Drop for Inside {
    #[inline]
    fn drop(&mut self) {
        if let Some((what, since)) = self.0 {
            end(what, since.elapsed());
        }
    }
}

fn end(what: In, took: Duration) {
    let _ = MINE.try_with(|mine| {
        mine.inside.set(false);
        if let Some(slot) = slot(mine) {
            let (ns, calls) = (&slot.ns[what as usize], &slot.calls[what as usize]);
            ns.store(ns.load(Relaxed) + took.as_nanos() as u64, Relaxed);
            calls.store(calls.load(Relaxed) + 1, Relaxed);
        }
    });
}

/// This thread is `role` to the title's frame.
pub(crate) fn role(role: Role) {
    if !on() {
        return;
    }
    let _ = MINE.try_with(|mine| {
        if let Some(slot) = slot(mine)
            && slot.roles.load(Relaxed) & role as u32 == 0
        {
            slot.roles.fetch_or(role as u32, Relaxed);
        }
    });
}

/// What thread `thread` is to the frame, as bits of [`Role`] (0: nothing
/// known, or it has no slot): for the stall's report of where threads are.
pub(crate) fn roles_of(thread: u32) -> u32 {
    let highest = (HIGHEST.load(Relaxed) as usize).min(SLOTS);
    SLOT[..highest].iter().find(|s| s.thread.load(Relaxed) == thread).map_or(0, |s| s.roles.load(Relaxed))
}

/// What is summed a few times a frame by whichever thread does it, and
/// taken at each present.
#[derive(Clone, Copy)]
#[repr(usize)]
pub(crate) enum Once {
    /// Microseconds in the game tick, the driver's sleep before it included.
    TickUs,
    /// Microseconds of the driver's sleep before the game tick.
    ReflexSleepUs,
    /// Microseconds asleep in waits for a frame event.
    EventSleepUs,
    /// The swap chain's `Present` calls (the title's and frame
    /// generation's), and their microseconds.
    SwapPresents,
    SwapPresentUs,
    /// Title lists given to `ExecuteCommandLists`.
    Lists,
}
const ONCES: usize = Once::Lists as usize + 1;

static ONCE: [AtomicU64; ONCES] = [const { AtomicU64::new(0) }; ONCES];

#[inline]
pub(crate) fn add(of: Once, n: u64) {
    if on() {
        ONCE[of as usize].fetch_add(n, Relaxed);
    }
}

/// The stages of a submission that are timed, in the order of
/// `crate::submitzones::Place`'s first ones, and what the line calls each.
pub(crate) const STAGE_NAMES: [&str; 17] = [
    "waiting for the submission lock",
    "the card-order plan",
    "the check against the flights (its waits for them included)",
    "the sweep",
    "views that waited and the begin",
    "the write-watch asking (its rechecks' waits included)",
    "the lists' steps",
    "preludes",
    "the refreshes' flush",
    "snapshots",
    "buffer piece sends",
    "texture sends",
    "small and heap sends",
    "the card's work before the lists",
    "the host's ExecuteCommandLists and signals",
    "after the send",
    "a waited-for submission's wait and return",
];

/// Microseconds in each stage of [`STAGE_NAMES`], all submitting threads,
/// since the start.
static STAGE_US: [AtomicU64; STAGE_NAMES.len()] = [const { AtomicU64::new(0) }; STAGE_NAMES.len()];

/// A submitting thread was `us` microseconds in stage `at` of a submission
/// (`crate::submitzones`; a place that is no stage of one is not counted).
pub(crate) fn stage(at: usize, us: u64) {
    if let Some(sum) = STAGE_US.get(at) {
        sum.fetch_add(us, Relaxed);
    }
}

/// The line of the submissions' stages: `us` over `frames` frames, the
/// longest first, those under a hundredth of a millisecond a frame left
/// out. "preparing" of the first line is the stages from the write-watch
/// asking to the card's work before the lists, less their waits for
/// flights.
fn stages_line(over: &str, us: &[u64; STAGE_NAMES.len()], frames: u64) -> String {
    let frames = frames.max(1) as f64;
    let mut by: Vec<(f64, &str)> = us.iter().zip(STAGE_NAMES).map(|(&us, name)| (us as f64 / 1e3 / frames, name)).collect();
    by.sort_by(|a, b| b.0.total_cmp(&a.0));
    let said: Vec<String> = by.iter().filter(|(ms, _)| *ms >= 0.01).map(|(ms, name)| format!("{name} {ms:.2} ms")).collect();
    format!(
        "  submissions by stage, per frame {over} ({:.1} ms in all): {}",
        us.iter().sum::<u64>() as f64 / 1e3 / frames,
        if said.is_empty() { "nothing".to_owned() } else { said.join(", ") }
    )
}

/// A swap chain's `Present` took `took`.
pub(crate) fn swap_present(took: Duration) {
    add(Once::SwapPresents, 1);
    add(Once::SwapPresentUs, took.as_micros() as u64);
}

/// When the game tick being run began and when the title's present being
/// made was called, in `crate::host::now_us`'s microseconds plus one (0:
/// none).
static TICK_BEGAN: AtomicU64 = AtomicU64::new(0);
static PRESENT_BEGAN: AtomicU64 = AtomicU64::new(0);

/// The title's update thread is about to run a game tick.
pub(crate) fn tick_begins() {
    if on() {
        role(Role::Update);
        TICK_BEGAN.store(crate::host::now_us() + 1, Relaxed);
    }
}

/// The game tick has returned.
pub(crate) fn tick_ends() {
    let began = TICK_BEGAN.swap(0, Relaxed);
    if began != 0 {
        add(Once::TickUs, (crate::host::now_us() + 1).saturating_sub(began));
    }
}

/// The title calls its present.
pub(crate) fn present_begins() {
    if on() {
        role(Role::Presenting);
        PRESENT_BEGAN.store(crate::host::now_us() + 1, Relaxed);
    }
}

/// A frame's figures taken at every present, in microseconds unless said.
#[derive(Clone, Copy)]
#[repr(usize)]
enum A {
    Interval,
    /// Counts.
    Draws,
    Submissions,
    Lists,
    Execute,
    Preparing,
    Copies,
    CardWait,
    CopyBack,
    Present,
    /// A count, then its microseconds.
    SwapPresents,
    SwapPresent,
    Sync,
    EventSleep,
    Tick,
    ReflexSleep,
    CardIdle,
    ProcessCpu,
    ThreadsCpu,
    UpdateCpu,
    RenderCpu,
    PresentingCpu,
    /// A count, then its nanoseconds.
    Faults,
    FaultNs,
}
const ALL: usize = A::FaultNs as usize + 1;

/// The frequent groups, in [`In`]'s order.
const FREQUENTS: usize = GROUPS - FREQUENT;
/// A timed frame's figures: its microseconds, then per frequent group the
/// nanoseconds and the calls, then these.
const T_NS: usize = 1;
const T_CALLS: usize = T_NS + FREQUENTS;
/// Threads that made list calls, and the most nanoseconds one of them was
/// in them.
const T_THREADS: usize = T_CALLS + FREQUENTS;
const T_BUSIEST: usize = T_THREADS + 1;
/// Nanoseconds inside the layer's calls of any kind, by the thread's role:
/// update, render, presenting, none.
const T_BY_ROLE: usize = T_BUSIEST + 1;
const TIMES: usize = T_BY_ROLE + 4;

/// One frame's figures.
struct Frame {
    all: [u64; ALL],
    timed: Option<[u64; TIMES]>,
}

/// Frames' figures summed.
#[derive(Clone)]
struct Sums {
    frames: u64,
    all: [u64; ALL],
    timed_frames: u64,
    timed: [u64; TIMES],
}

impl Sums {
    const fn new() -> Sums {
        Sums { frames: 0, all: [0; ALL], timed_frames: 0, timed: [0; TIMES] }
    }

    fn add(&mut self, frame: &Frame) {
        self.frames += 1;
        for (sum, n) in self.all.iter_mut().zip(frame.all) {
            *sum += n;
        }
        if let Some(timed) = frame.timed {
            self.timed_frames += 1;
            for (sum, n) in self.timed.iter_mut().zip(timed) {
                *sum += n;
            }
        }
    }

    /// The three lines of these sums, each figure divided by its frames:
    /// `over` says which frames they are, `threads` how many threads have
    /// called the layer, `busiest` the most processor microseconds one of
    /// them had in all these frames, `every` the frames between two whose
    /// calls are timed.
    fn lines(&self, over: &str, threads: usize, busiest: u64, every: u32) -> [String; 3] {
        let frames = self.frames.max(1) as f64;
        let n = |of: A| self.all[of as usize] as f64 / frames;
        let ms = |of: A| n(of) / 1e3;
        let first = format!(
            "frame costs per frame {over} ({} frames, {:.1} ms between presents; {:.0} draws, {:.1} title lists, {:.1} host \
             submissions): the title's ExecuteCommandLists {:.1} ms, its queue and fence signals and waits {:.2} ms, its \
             present {:.1} ms, its waits for a frame event asleep {:.1} ms; the swap chain's Present {:.2} calls {:.1} ms \
             (the title's and frame generation's); submissions: preparing {:.1} ms (title memory's copies {:.1} of it), \
             waiting for the card {:.1} ms, copying back {:.1} ms",
            self.frames,
            ms(A::Interval),
            n(A::Draws),
            n(A::Lists),
            n(A::Submissions),
            ms(A::Execute),
            ms(A::Sync),
            ms(A::Present),
            ms(A::EventSleep),
            n(A::SwapPresents),
            ms(A::SwapPresent),
            ms(A::Preparing),
            ms(A::Copies),
            ms(A::CardWait),
            ms(A::CopyBack),
        );
        let queued = (ms(A::Interval) - ms(A::CardIdle)).max(0.0);
        let second = format!(
            "  the game tick {:.1} ms ({:.1} of it the driver's sleep before it); the card had work of ours queued {:.1} ms \
             ({:.0}% of the frame); processor time: the process {:.0} ms, of it the {threads} threads that have called the \
             layer {:.0} ms (update {:.1}, render {:.1}, presenting {:.1}; the busiest {:.1}); writes the guards took \
             {:.0}, {:.2} ms",
            ms(A::Tick),
            ms(A::ReflexSleep),
            queued,
            if ms(A::Interval) > 0.0 { 100.0 * queued / ms(A::Interval) } else { 0.0 },
            ms(A::ProcessCpu),
            ms(A::ThreadsCpu),
            ms(A::UpdateCpu),
            ms(A::RenderCpu),
            ms(A::PresentingCpu),
            busiest as f64 / 1e3 / frames,
            n(A::Faults),
            n(A::FaultNs) / 1e6,
        );
        if self.timed_frames == 0 {
            return [first, second, format!("  the title's other calls were timed in none of those frames (one in {every} is)")];
        }
        let frames = self.timed_frames as f64;
        let t = |at: usize| self.timed[at] as f64 / frames;
        let group = |of: In| {
            let at = of as usize - FREQUENT;
            format!("{:.1} ms in {:.0} calls", t(T_NS + at) / 1e6, t(T_CALLS + at))
        };
        let recorded = t(T_NS + In::Draws as usize - FREQUENT) + t(T_NS + In::Lists as usize - FREQUENT);
        let third = format!(
            "  the title's other calls, timed in {} of those frames (one in {every}; {:.1} ms between their presents): list \
             state and draws {}, other list calls {}, views {}, resources {}, pipelines {}, the upscaler's dispatch {}; \
             list calls came from {:.1} threads, {:.1} ms summed ({:.2} of the frame's time; {:.1} ms on the busiest); in \
             any call of the layer by thread: update {:.1} ms, render {:.1}, presenting {:.1}, the others {:.1}",
            self.timed_frames,
            t(0) / 1e3,
            group(In::Draws),
            group(In::Lists),
            group(In::Views),
            group(In::Resources),
            group(In::Pipelines),
            group(In::Upscaler),
            t(T_THREADS),
            recorded / 1e6,
            if t(0) > 0.0 { recorded / 1e3 / t(0) } else { 0.0 },
            t(T_BUSIEST) / 1e6,
            t(T_BY_ROLE) / 1e6,
            t(T_BY_ROLE + 1) / 1e6,
            t(T_BY_ROLE + 2) / 1e6,
            t(T_BY_ROLE + 3) / 1e6,
        );
        [first, second, third]
    }
}

/// How much a count that only grows, or one that a line takes back to 0
/// now and then, has grown since `last`; `last` becomes `now`.
fn grown(last: &mut u64, now: u64) -> u64 {
    let by = if now >= *last { now - *last } else { now };
    *last = now;
    by
}

/// `crate::host`'s counts as they stand at a present: draws and host
/// submissions so far; and those its frame line takes back to 0 every
/// second ([`Costs::taken`]), in microseconds: the submissions' preparing
/// and wait for the card, title memory's copies, the copying back, and the
/// time the card had nothing of ours queued.
pub(crate) struct Counts {
    pub(crate) draws: u64,
    pub(crate) submissions: u64,
    pub(crate) taken: [u64; 5],
}

/// A thread that has a slot, as the presenting thread last read it.
struct Watched {
    /// The slot's claims and thread when the handle was opened.
    claims: u32,
    thread: u32,
    /// The thread, opened for its times (null: not opened).
    handle: windows_sys::Win32::Foundation::HANDLE,
    /// Its processor time and its slot's sums at the last present.
    cpu: u64,
    ns: [u64; GROUPS],
    calls: [u64; GROUPS],
    /// Its processor microseconds in the frames of each of [`Costs::sums`].
    cpu_in: [u64; 3],
}

/// The sums since the last line, of the run, and of the run's slow frames.
const WINDOW: usize = 0;
const RUN: usize = 1;
const SLOW: usize = 2;

/// The frames' costs, kept by the thread that presents.
pub(crate) struct Costs {
    every: u32,
    presents: u64,
    /// Whether the frame now running has its frequent calls timed.
    timed: bool,
    host: [u64; 7],
    faults: [u64; 2],
    process: u64,
    threads: Vec<Watched>,
    sums: [Sums; 3],
    /// When the run's lines were last said.
    said: Option<Instant>,
    /// [`STAGE_US`] as the last line read it.
    stages: [u64; STAGE_NAMES.len()],
}

// SAFETY: the handles are thread handles of this process, used by
// whichever thread holds the presenter.
unsafe impl Send for Costs {}

impl Drop for Costs {
    fn drop(&mut self) {
        for thread in &mut self.threads {
            close(&mut thread.handle);
        }
        TIMED.store(false, Relaxed);
    }
}

fn close(handle: &mut windows_sys::Win32::Foundation::HANDLE) {
    if !handle.is_null() {
        // SAFETY: a handle `OpenThread` gave, closed once.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(*handle) };
        *handle = std::ptr::null_mut();
    }
}

fn micros(t: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    (u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)) / 10
}

/// The processor microseconds (user and kernel) of the thread `handle`,
/// or of the process with none.
fn cpu(handle: Option<windows_sys::Win32::Foundation::HANDLE>) -> u64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes, GetThreadTimes};
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: a thread handle opened for its times or our own process,
    // and four valid out pointers.
    let ok = unsafe {
        match handle {
            Some(thread) => GetThreadTimes(thread, &mut created, &mut exited, &mut kernel, &mut user),
            None => GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut kernel, &mut user),
        }
    };
    if ok == 0 { 0 } else { micros(user) + micros(kernel) }
}

impl Costs {
    pub(crate) fn new() -> Costs {
        let every = every();
        if every != 0 {
            tracing::info!(
                "frame costs: said with the frame line; the title's list, view, resource and pipeline calls are timed in \
                 one frame in {every} (LARP_FRAME_COSTS)"
            );
        }
        Costs {
            every,
            presents: 0,
            timed: false,
            host: [0; 7],
            faults: [0; 2],
            process: cpu(None),
            threads: Vec::new(),
            sums: [const { Sums::new() }; 3],
            said: None,
            stages: [0; STAGE_NAMES.len()],
        }
    }

    /// A frame was presented `us` microseconds after the one before
    /// (`None`: the first), with `counts` as they stand.
    pub(crate) fn frame(&mut self, us: Option<u32>, counts: &Counts) {
        if self.every == 0 {
            return;
        }
        let mut all = [0u64; ALL];
        let now = [counts.draws, counts.submissions].into_iter().chain(counts.taken);
        let mut host = [0u64; 7];
        for ((by, last), now) in host.iter_mut().zip(&mut self.host).zip(now) {
            *by = grown(last, now);
        }
        all[A::Draws as usize] = host[0];
        all[A::Submissions as usize] = host[1];
        for (of, by) in [A::Preparing, A::CardWait, A::Copies, A::CopyBack, A::CardIdle].into_iter().zip(&host[2..]) {
            all[of as usize] = *by;
        }
        use crate::runcopies::Of;
        all[A::Faults as usize] = grown(&mut self.faults[0], crate::runcopies::sum(Of::Faults));
        all[A::FaultNs as usize] = grown(&mut self.faults[1], crate::runcopies::sum(Of::FaultNs));
        let once: [u64; ONCES] = std::array::from_fn(|i| ONCE[i].swap(0, Relaxed));
        all[A::Tick as usize] = once[Once::TickUs as usize];
        all[A::ReflexSleep as usize] = once[Once::ReflexSleepUs as usize];
        all[A::EventSleep as usize] = once[Once::EventSleepUs as usize];
        all[A::SwapPresents as usize] = once[Once::SwapPresents as usize];
        all[A::SwapPresent as usize] = once[Once::SwapPresentUs as usize];
        all[A::Lists as usize] = once[Once::Lists as usize];
        let began = PRESENT_BEGAN.swap(0, Relaxed);
        if began != 0 {
            all[A::Present as usize] = (crate::host::now_us() + 1).saturating_sub(began);
        }
        let process = cpu(None);
        all[A::ProcessCpu as usize] = process.saturating_sub(std::mem::replace(&mut self.process, process));
        // The threads' slots: their processor time, and what they summed.
        let mut timed = [0u64; TIMES];
        let highest = (HIGHEST.load(Relaxed) as usize).min(SLOTS);
        while self.threads.len() < highest {
            self.threads.push(Watched {
                claims: 0,
                thread: 0,
                handle: std::ptr::null_mut(),
                cpu: 0,
                ns: [0; GROUPS],
                calls: [0; GROUPS],
                cpu_in: [0; 3],
            });
        }
        let slow = us.is_some_and(|us| u64::from(us) >= SLOW_US);
        for (slot, thread) in SLOT.iter().zip(&mut self.threads) {
            let (claims, id) = (slot.claims.load(Relaxed), slot.thread.load(Relaxed));
            let mut ran = 0;
            if (thread.claims, thread.thread) != (claims, id) {
                close(&mut thread.handle);
                (thread.claims, thread.thread) = (claims, id);
                if id != 0 {
                    use windows_sys::Win32::System::Threading::{OpenThread, THREAD_QUERY_LIMITED_INFORMATION};
                    // SAFETY: a plain call; the handle is closed when the
                    // slot changes hands or with `self`.
                    thread.handle = unsafe { OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, id) };
                }
                thread.cpu = if thread.handle.is_null() { 0 } else { cpu(Some(thread.handle)) };
            } else if !thread.handle.is_null() {
                let now = cpu(Some(thread.handle));
                ran = now.saturating_sub(std::mem::replace(&mut thread.cpu, now));
            }
            let roles = slot.roles.load(Relaxed);
            if us.is_some() {
                thread.cpu_in[WINDOW] += ran;
                thread.cpu_in[RUN] += ran;
                if slow {
                    thread.cpu_in[SLOW] += ran;
                }
            }
            all[A::ThreadsCpu as usize] += ran;
            for (role, of) in [(Role::Update, A::UpdateCpu), (Role::Render, A::RenderCpu), (Role::Presenting, A::PresentingCpu)] {
                if roles & role as u32 != 0 {
                    all[of as usize] += ran;
                }
            }
            let ns: [u64; GROUPS] = std::array::from_fn(|g| grown(&mut thread.ns[g], slot.ns[g].load(Relaxed)));
            let calls: [u64; GROUPS] = std::array::from_fn(|g| grown(&mut thread.calls[g], slot.calls[g].load(Relaxed)));
            all[A::Execute as usize] += ns[In::Execute as usize] / 1000;
            all[A::Sync as usize] += ns[In::Sync as usize] / 1000;
            for g in FREQUENT..GROUPS {
                timed[T_NS + g - FREQUENT] += ns[g];
                timed[T_CALLS + g - FREQUENT] += calls[g];
            }
            let lists = ns[In::Draws as usize] + ns[In::Lists as usize];
            if calls[In::Draws as usize] + calls[In::Lists as usize] > 0 {
                timed[T_THREADS] += 1;
                timed[T_BUSIEST] = timed[T_BUSIEST].max(lists);
            }
            let role = if roles & Role::Update as u32 != 0 {
                0
            } else if roles & Role::Render as u32 != 0 {
                1
            } else if roles & Role::Presenting as u32 != 0 {
                2
            } else {
                3
            };
            timed[T_BY_ROLE + role] += ns.iter().sum::<u64>();
        }
        // The presenting thread is also in its present and asleep for
        // its frame events.
        timed[T_BY_ROLE + 2] += (all[A::Present as usize] + all[A::EventSleep as usize]) * 1000;
        let was_timed = std::mem::replace(&mut self.timed, self.presents.is_multiple_of(u64::from(self.every)));
        self.presents += 1;
        TIMED.store(self.timed, Relaxed);
        let Some(us) = us else { return };
        all[A::Interval as usize] = u64::from(us);
        timed[0] = u64::from(us);
        let frame = Frame { all, timed: was_timed.then_some(timed) };
        self.sums[WINDOW].add(&frame);
        self.sums[RUN].add(&frame);
        if slow {
            self.sums[SLOW].add(&frame);
        }
    }

    /// The frame line took its counts back to 0 ([`Counts::taken`]).
    pub(crate) fn taken(&mut self) {
        for last in &mut self.host[2..] {
            *last = 0;
        }
    }

    fn say(&self, which: usize, over: &str) {
        let threads = self.threads.iter().filter(|t| t.thread != 0).count();
        let busiest = self.threads.iter().map(|t| t.cpu_in[which]).max().unwrap_or(0);
        for line in self.sums[which].lines(over, threads, busiest, self.every) {
            tracing::info!("{line}");
        }
    }

    /// With the frame line: the frames since the last such line, and once
    /// a minute the run's so far and its slow frames'. The last of each in
    /// a log is the run's.
    pub(crate) fn line(&mut self) {
        if self.every == 0 || self.sums[WINDOW].frames == 0 {
            return;
        }
        self.say(WINDOW, "since the last such line");
        let stages: [u64; STAGE_NAMES.len()] = std::array::from_fn(|i| STAGE_US[i].load(Relaxed));
        let since: [u64; STAGE_NAMES.len()] = std::array::from_fn(|i| stages[i].saturating_sub(self.stages[i]));
        self.stages = stages;
        tracing::info!("{}", stages_line("since the last such line", &since, self.sums[WINDOW].frames));
        self.sums[WINDOW] = Sums::new();
        for thread in &mut self.threads {
            thread.cpu_in[WINDOW] = 0;
        }
        if self.said.is_some_and(|said| said.elapsed() < Duration::from_secs(60)) {
            return;
        }
        self.said = Some(Instant::now());
        self.say(RUN, "over the run");
        tracing::info!("{}", stages_line("over the run", &stages, self.sums[RUN].frames));
        if self.sums[SLOW].frames > 0 {
            self.say(SLOW, "over the run's frames of 50 ms or longer");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{A, ALL, Frame, FREQUENT, In, Sums, T_BUSIEST, T_BY_ROLE, T_CALLS, T_NS, T_THREADS, TIMES, every_of, grown};
    use super::{Costs, Counts, RUN, Role, SLOT, enter, enter_always, role, thread_id};
    use std::sync::atomic::Ordering::Relaxed;
    use std::time::Duration;

    /// A thread's calls are summed in its slot and read at a present with
    /// its processor time; a call inside another counts with the outer
    /// one; the thread's end frees the slot and the next present closes
    /// its handle. (Other tests' threads may have slots too: what is
    /// asserted is this thread's, and sums at least as large.)
    #[test]
    fn a_threads_calls_reach_the_frames_sums_and_its_handle_is_closed_when_it_ends() {
        let counts = Counts { draws: 0, submissions: 0, taken: [0; 5] };
        let mut costs = Costs::new();
        assert_ne!(costs.every, 0, "the test runs without LARP_FRAME_COSTS=0");
        // The first present: the frame that follows is timed.
        costs.frame(None, &counts);
        assert!(costs.timed);
        let (said, hear) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::spawn(move || {
            role(Role::Render);
            let id = thread_id();
            let mine = SLOT.iter().find(|slot| slot.thread.load(Relaxed) == id).expect("the thread has a slot");
            let inner = mine.calls[In::Lists as usize].load(Relaxed);
            {
                let _outer = enter(In::Draws);
                let _inner = enter(In::Lists);
                std::thread::sleep(Duration::from_millis(20));
            }
            {
                let _always = enter_always(In::Execute);
                std::thread::sleep(Duration::from_millis(5));
            }
            said.send((id, mine.calls[In::Lists as usize].load(Relaxed) - inner)).unwrap();
            let _ = wait.recv();
        });
        let (id, inner) = hear.recv().unwrap();
        assert_eq!(inner, 0, "the call inside another is not counted apart");
        let at = SLOT.iter().position(|slot| slot.thread.load(Relaxed) == id).expect("the thread has a slot");
        let draws = In::Draws as usize;
        costs.frame(Some(30_000), &counts);
        let watched = &costs.threads[at];
        assert_eq!(watched.thread, id);
        assert!(!watched.handle.is_null(), "the thread is opened for its times");
        let run = &costs.sums[RUN];
        assert_eq!((run.frames, run.timed_frames), (1, 1));
        assert!(run.timed[T_NS + draws - FREQUENT] >= 20_000_000);
        assert!(run.timed[T_CALLS + draws - FREQUENT] >= 1);
        assert!(run.timed[T_THREADS] >= 1 && run.timed[T_BUSIEST] >= 20_000_000);
        assert!(run.timed[T_BY_ROLE + 1] >= 25_000_000, "the render thread's calls of both kinds");
        assert!(run.all[A::Execute as usize] >= 5_000);
        assert_eq!(run.all[A::Interval as usize], 30_000);
        // The second frame of eight is not timed.
        assert!(!costs.timed);
        assert!(enter(In::Draws).0.is_none());
        go.send(()).unwrap();
        thread.join().unwrap();
        assert_eq!(SLOT[at].thread.load(Relaxed), 0, "the slot is free when its thread has ended");
        costs.frame(Some(30_000), &counts);
        // Unless another test's thread took the slot at once, it has no handle.
        let watched = &costs.threads[at];
        assert!(watched.thread != id || watched.handle.is_null());
        assert!(watched.thread != 0 || watched.handle.is_null());
    }

    #[test]
    fn the_switch_as_a_count_of_frames() {
        assert_eq!(every_of(None), 8);
        assert_eq!(every_of(Some("0")), 0);
        assert_eq!(every_of(Some(" OFF ")), 0);
        assert_eq!(every_of(Some("all")), 1);
        assert_eq!(every_of(Some("1")), 8);
        assert_eq!(every_of(Some("on")), 8);
        assert_eq!(every_of(Some("32")), 32);
    }

    #[test]
    fn a_count_taken_back_to_0_grows_from_0() {
        let mut last = 0;
        assert_eq!(grown(&mut last, 700), 700);
        assert_eq!(grown(&mut last, 1_000), 300);
        // Taken by a line, then 40 more.
        assert_eq!(grown(&mut last, 40), 40);
        assert_eq!(last, 40);
    }

    /// A frame of `ms` milliseconds with every figure a part of it.
    fn frame(ms: u64, timed: bool) -> Frame {
        let mut all = [0; ALL];
        let us = ms * 1000;
        for (of, n) in [
            (A::Interval, us),
            (A::Draws, 6000),
            (A::Submissions, 12),
            (A::Lists, 30),
            (A::Execute, us / 10),
            (A::Preparing, us / 20),
            (A::Copies, us / 40),
            (A::CardWait, 500),
            (A::CopyBack, 100),
            (A::Present, 1_500),
            (A::SwapPresents, 3),
            (A::SwapPresent, 900),
            (A::Sync, 20),
            (A::EventSleep, us / 4),
            (A::Tick, us),
            (A::ReflexSleep, 2_000),
            (A::CardIdle, us / 2),
            (A::ProcessCpu, us * 8),
            (A::ThreadsCpu, us * 3),
            (A::UpdateCpu, us / 2),
            (A::RenderCpu, us),
            (A::PresentingCpu, us / 5),
            (A::Faults, 10),
            (A::FaultNs, 50_000),
        ] {
            all[of as usize] = n;
        }
        let mut t = [0; TIMES];
        t[0] = us;
        let at = |of: In| of as usize - FREQUENT;
        (t[T_NS + at(In::Draws)], t[T_CALLS + at(In::Draws)]) = (ms * 400_000, 90_000);
        (t[T_NS + at(In::Lists)], t[T_CALLS + at(In::Lists)]) = (ms * 100_000, 2_000);
        (t[T_NS + at(In::Views)], t[T_CALLS + at(In::Views)]) = (1_500_000, 300);
        (t[T_THREADS], t[T_BUSIEST]) = (4, ms * 250_000);
        t[T_BY_ROLE + 1] = ms * 250_000;
        t[T_BY_ROLE + 3] = ms * 250_000;
        Frame { all, timed: timed.then_some(t) }
    }

    #[test]
    fn the_lines_are_per_frame_of_their_own_frames() {
        let mut sums = Sums::new();
        // Three frames of 20 ms and one of 60, which alone is timed.
        for _ in 0..3 {
            sums.add(&frame(20, false));
        }
        sums.add(&frame(60, true));
        assert_eq!((sums.frames, sums.timed_frames), (4, 1));
        // The busiest thread: 100 ms of processor time in the four frames.
        let [first, second, third] = sums.lines("over the run", 9, 100_000, 8);
        assert_eq!(
            first,
            "frame costs per frame over the run (4 frames, 30.0 ms between presents; 6000 draws, 30.0 title lists, 12.0 \
             host submissions): the title's ExecuteCommandLists 3.0 ms, its queue and fence signals and waits 0.02 ms, \
             its present 1.5 ms, its waits for a frame event asleep 7.5 ms; the swap chain's Present 3.00 calls 0.9 ms \
             (the title's and frame generation's); submissions: preparing 1.5 ms (title memory's copies 0.8 of it), \
             waiting for the card 0.5 ms, copying back 0.1 ms"
        );
        assert_eq!(
            second,
            "  the game tick 30.0 ms (2.0 of it the driver's sleep before it); the card had work of ours queued 15.0 ms \
             (50% of the frame); processor time: the process 240 ms, of it the 9 threads that have called the layer 90 ms \
             (update 15.0, render 30.0, presenting 6.0; the busiest 25.0); writes the guards took 10, 0.05 ms"
        );
        // Of the one timed frame, 60 ms long: 24 + 6 ms of list calls.
        assert_eq!(
            third,
            "  the title's other calls, timed in 1 of those frames (one in 8; 60.0 ms between their presents): list state \
             and draws 24.0 ms in 90000 calls, other list calls 6.0 ms in 2000 calls, views 1.5 ms in 300 calls, resources \
             0.0 ms in 0 calls, pipelines 0.0 ms in 0 calls, the upscaler's dispatch 0.0 ms in 0 calls; list calls came \
             from 4.0 threads, 30.0 ms summed (0.50 of the frame's time; 15.0 ms on the busiest); in any call of the layer \
             by thread: update 0.0 ms, render 15.0, presenting 0.0, the others 15.0"
        );
        // The stages: per frame, the longest first, the negligible left out.
        let mut us = [0u64; super::STAGE_NAMES.len()];
        us[crate::submitzones::Place::Steps as usize] = 24_000;
        us[crate::submitzones::Place::Flush as usize] = 8_000;
        us[crate::submitzones::Place::Execute as usize] = 30_000;
        us[crate::submitzones::Place::Sweep as usize] = 20;
        assert_eq!(
            super::stages_line("over the run", &us, 4),
            "  submissions by stage, per frame over the run (15.5 ms in all): the host's ExecuteCommandLists and signals \
             7.50 ms, the lists' steps 6.00 ms, the refreshes' flush 2.00 ms"
        );
        assert_eq!(
            super::stages_line("since the last such line", &[0; super::STAGE_NAMES.len()], 0),
            "  submissions by stage, per frame since the last such line (0.0 ms in all): nothing"
        );
        assert_eq!(crate::submitzones::Place::Sync as usize + 1, super::STAGE_NAMES.len());
        let mut none = Sums::new();
        none.add(&frame(20, false));
        assert_eq!(
            none.lines("since the last such line", 1, 0, 8)[2],
            "  the title's other calls were timed in none of those frames (one in 8 is)"
        );
    }
}
