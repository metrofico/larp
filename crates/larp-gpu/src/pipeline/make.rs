//! Host pipelines are made by workers, from the start on: every pipeline
//! the list of an earlier run names ([`listed`], `super::created`) and
//! every one the title creates is queued at once, and the title is kept at
//! its menu until the queue is empty ([`holding_input`]), with the count
//! across the top of the picture ([`progress`]). Translating a shader and
//! the host driver's compile take from milliseconds to seconds each, and
//! the title draws with any of its 84,000 pipelines with no word before:
//! made at the first draw, each held the title's thread for its making
//! (one run: 1,050 first uses in 19 minutes of driving, 809 made by
//! title threads).
//!
//! A draw or dispatch whose pipeline is still not made (a first run has no
//! list, and the title creates its second batch 23 s before its world)
//! asks for it ahead of the queue and waits ([`ready`]).
//!
//! By default, a graphics pipeline made before any draw asked for it is released as
//! soon as it is made ([`Pending::make`]): what its making leaves is its
//! cached blob on disk (`super::blobs`), compiled if the host had none or
//! refused the one it had, and the first draw with it makes it again from
//! that blob, in milliseconds, on the thread that asks ([`claim`]). Kept
//! alive, each of the 95,000 held its own cache of the driver's code and
//! its SPIR-V in the host's memory for the whole run (11.7 GB resident in
//! one run, the size of the blobs on disk), for the few thousand a
//! session draws with. Set `keep_graphics_pipelines = on` or
//! `LARP_KEEP_GRAPHICS_PIPELINES=1` to retain those pipelines through first use.
//!
//! The graphics pipelines the draws of earlier runs asked for are made at
//! the start with the others and kept ([`want`], `LARP_PIPELINE_KEEP_MB`):
//! each first draw of a session otherwise makes its pipeline again from
//! the blob on the title's thread, a blob's read and the driver's load at
//! every one, in runs of them wherever the world shows something new.
//! Which ones is the list's word (`super::created::note_drawn`): the last
//! run's first, as many as their blobs fit in the budget, so what is kept
//! with no draw asking is bounded by it and not the whole set.
//!
//! A released graphics pipeline is made again ahead of its first draw
//! where one can be expected ([`predict`], `LARP_PIPELINE_AHEAD`): by a
//! worker, kept until the draw asks or the room for such is needed for a
//! later one ([`pool_in`]). The title says which pipeline a draw uses only
//! as it records that draw, on the thread that then stands for the making
//! (one run: 1,632 first asks in 5 minutes of play, 67.7 s of its threads'
//! time, 41 ms each; runs of them on one thread held a frame 0.6 to 4.4 s).
//! What it says earlier is its creations: the first ask for one pipeline
//! has the workers make those created next to it and those of its shaders.
//!
//! A compute pipeline is kept from its making on, as the title holds its
//! own: it creates each of its few thousand before its world. They are the
//! slowest to make again from a blob, a thread that dispatches with one not
//! made makes it itself, and a dispatch dropped meanwhile loses what later
//! passes and frames read ([`Pending::lasting`]).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::Shader;
use super::host::{GraphicsState, HostPipeline};

/// What a host pipeline is made from, and the host pipeline once made.
pub(crate) struct Pending {
    shaders: Vec<Arc<Shader>>,
    pub(crate) graphics: Option<Box<GraphicsState>>,
    queue_state: AtomicU8,
    made: OnceLock<Option<HostPipeline>>,
    /// What identifies it across runs (shader containers and state).
    key: String,
    /// The frame a draw or dispatch first asked for it in ([`first_ask`]).
    asked: AtomicU64,
    /// It was made with nothing asking for it and released
    /// ([`Pending::make`]): the title's creation of it queues it no more
    /// ([`queue`]), the first draw or dispatch with it does.
    warmed: AtomicBool,
    /// Draws and dispatches dropped while it was being made: how many, the
    /// first and the last frame ([`note_dropped`]).
    #[cfg(feature = "diagnostics")]
    dropped: Mutex<Option<(u64, u64, u64)>>,
    /// A budgeted wait already dropped a draw or dispatch with this
    /// pipeline: never budget-drop it again (`ready` waits in full), so a
    /// one-time draw unknown to [`Pending::lasting`] can only be lost once
    /// per pipeline, not forever (#335).
    dropped_once: AtomicBool,
    /// The quad mask variant of this one's pipeline ([`Pending::quad_of`]),
    /// made with its graphics state.
    base: Option<Arc<Pending>>,
    /// A draw of an earlier run asked for it, and it is within what a start
    /// keeps ([`want`]): made at the start and kept as one a draw has asked
    /// for is.
    wanted: AtomicBool,
    /// The bytes of the blob it was last made with (0: none, or not known).
    blob_bytes: AtomicU64,
    /// It is in the list of those drawn with ([`Pending::note_drawn`]).
    drawn_noted: AtomicBool,
    /// The list of earlier runs named it, or its variant ([`listed`]): a
    /// start queues it before the title is let past its menu.
    listed: AtomicBool,
    /// Where it stands among the listed creations and among this run's
    /// ([`placed`]; `u32::MAX`: not there).
    order: [AtomicU32; 2],
    /// What had it made ahead last ([`predict`]): 0 nothing, else 1 + the
    /// number in [`BY`].
    ahead_by: AtomicU8,
    /// Made ahead and asked for by nothing yet, with its blob's bytes: one
    /// of [`Queue::pool`], and `pooled` says so. Under the queue's lock.
    ahead_made: Mutex<Option<(HostPipeline, u64)>>,
    pooled: AtomicBool,
    /// A start has done for it what its lists say ([`at_start`]), once.
    planned: AtomicBool,
    /// A quad mask variant no draw of any run asked for, made at the start
    /// for a pipeline kept from it ([`at_start`], [`variants_ahead`]).
    ahead_variant: AtomicBool,
    /// Kept from the start on a guess, not for a draw of this install's
    /// earlier runs: a variant made ahead, or one the seed list names
    /// ([`at_start`]). Kept only within [`GUESS_ROOM`] ([`guess_fits`]).
    guessed: AtomicBool,
}

// SAFETY: D3D12 objects are free-threaded; the graphics state (whose input
// elements point into its own names) is only read after creation.
unsafe impl Send for Pending {}
// SAFETY: as above.
unsafe impl Sync for Pending {}

impl Pending {
    pub(crate) fn new(shaders: Vec<Arc<Shader>>, graphics: Option<Box<GraphicsState>>) -> Pending {
        let key = key_of(shaders.iter().map(|s| (s.stage, s.hash.as_str())), graphics.as_deref());
        Pending {
            shaders,
            graphics,
            queue_state: AtomicU8::new(NOT_QUEUED),
            made: OnceLock::new(),
            key,
            asked: AtomicU64::new(u64::MAX),
            warmed: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            dropped_once: AtomicBool::new(false),
            base: None,
            wanted: AtomicBool::new(false),
            blob_bytes: AtomicU64::new(0),
            drawn_noted: AtomicBool::new(false),
            listed: AtomicBool::new(false),
            order: [const { AtomicU32::new(u32::MAX) }; 2],
            ahead_by: AtomicU8::new(0),
            ahead_made: Mutex::new(None),
            pooled: AtomicBool::new(false),
            planned: AtomicBool::new(false),
            ahead_variant: AtomicBool::new(false),
            guessed: AtomicBool::new(false),
        }
    }

    /// What the quad mask variant of `base`'s host pipeline is made from
    /// (`super::quad_pipeline`): the same shaders and graphics state, and a key
    /// of its own.
    pub(crate) fn quad_of(base: &Arc<Pending>) -> Pending {
        Pending {
            shaders: base.shaders.clone(),
            graphics: None,
            queue_state: AtomicU8::new(NOT_QUEUED),
            made: OnceLock::new(),
            key: quad_key(&base.key),
            asked: AtomicU64::new(u64::MAX),
            warmed: AtomicBool::new(false),
            #[cfg(feature = "diagnostics")]
            dropped: Mutex::new(None),
            dropped_once: AtomicBool::new(false),
            base: Some(base.clone()),
            wanted: AtomicBool::new(false),
            blob_bytes: AtomicU64::new(0),
            drawn_noted: AtomicBool::new(false),
            listed: AtomicBool::new(false),
            order: [const { AtomicU32::new(u32::MAX) }; 2],
            ahead_by: AtomicU8::new(0),
            ahead_made: Mutex::new(None),
            pooled: AtomicBool::new(false),
            planned: AtomicBool::new(false),
            ahead_variant: AtomicBool::new(false),
            guessed: AtomicBool::new(false),
        }
    }

    /// What identifies it across runs ([`key_of`]).
    pub(crate) fn key(&self) -> &str {
        &self.key
    }

    /// Makes the host pipeline, and keeps it if it is a compute pipeline,
    /// if a draw has asked for it, if a draw of an earlier run did
    /// ([`want`]) or if it cannot be made (which is kept
    /// as the answer); a graphics pipeline nothing has asked for is
    /// released, its blob on disk, and stands as not queued again. That
    /// choice is made under the queue's lock, where a first ask queues it
    /// ([`start`]): an ask before the choice is seen by it, and one after
    /// finds the pipeline not queued.
    ///
    /// With `ahead` (a worker, for [`predict`]) it is made though nothing
    /// has asked, and then kept aside for the draw to come ([`pool_in`]),
    /// released for it as before.
    fn make(self: &Arc<Self>, ahead: bool) {
        if self.made.get().is_some() {
            return;
        }
        if let Some(why) = left_out(&self.shaders) {
            tracing::info!(pipeline = %self.key, reason = why, "pipeline: left out");
            let _ = self.made.set(None);
            let (lock, done) = &DONE;
            let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
            done.notify_all();
            return;
        }
        // A variant made ahead ([`at_start`]), with nothing asking yet: its
        // outcome and the worker's time are counted ([`VARIANTS`]).
        let variant_ahead =
            (self.ahead_variant.load(Ordering::Relaxed) && self.asked.load(Ordering::Relaxed) == u64::MAX).then(Instant::now);
        let variant_ahead_done = |outcome: usize| {
            if let Some(began) = variant_ahead {
                VARIANTS[outcome].fetch_add(1, Ordering::Relaxed);
                VARIANTS[V_US].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
            }
        };
        if variant_ahead.is_some() && !self.variant_possible() {
            // Not tried: a draw that asks for it is answered as before, and
            // says why then. (Under the queue's lock, as a release is.)
            let unasked = {
                let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
                let unasked = self.asked.load(Ordering::Relaxed) == u64::MAX;
                if unasked {
                    self.wanted.store(false, Ordering::Relaxed);
                    self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
                }
                unasked
            };
            if unasked {
                variant_ahead_done(V_NONE);
                let (lock, done) = &DONE;
                let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
                done.notify_all();
                return;
            }
        }
        let host = || match &self.base {
            None => HostPipeline::new(&self.shaders, self.graphics.as_deref(), false),
            Some(base) => {
                let made = HostPipeline::new(&self.shaders, base.graphics.as_deref(), true);
                if let Some(p) = &made {
                    tracing::debug!(shaders = ?self.shaders, pixel_stage_added = p.quad_stage, "quad mask variant: made");
                    #[cfg(feature = "diagnostics")]
                    crate::draw::quad_variant_made(p.quad_stage);
                }
                made
            }
        };
        // A graphics pipeline nothing has asked for is made only for its
        // blob (released below), so not at all when its blob is there
        // already (`super::blobs::unless_on_disk`): at a start after the
        // first, the listed ones were all read and created from their blobs
        // and released again, 102,687 in 43 to 47 s of the menu's hold
        // (two runs: 17 GB of blobs read). A draw asking for it
        // since makes it now; one asking later finds it released.
        //
        // With `keep_graphics_pipelines` (opt-in) an existing blob must
        // still become a live D3D12 object during warmup, including for a
        // quad-mask variant: nothing is made for its blob alone then.
        let compute = self.computes();
        let keep_all = !compute && keep_graphics_pipelines();
        let warming = !ahead && self.needs_blob_only(compute || keep_all || self.wanted.load(Ordering::Relaxed));
        let (mut made, passed) = super::blobs::unless_on_disk(warming, host);
        if passed {
            let released = self.release_if_unasked(false);
            if released {
                variant_ahead_done(V_PASSED);
                let (lock, done) = &DONE;
                let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
                done.notify_all();
                return;
            }
            made = host();
        }
        // (Of the creation this thread just made: `host` above.)
        let blob_bytes = super::blobs::last_bytes();
        let mut for_earlier = false;
        // Those made ahead that its keeping has released: let go once the
        // queue's lock is.
        let mut over = Vec::new();
        let mut aside = false;
        let guessed = self.guessed.load(Ordering::Relaxed);
        let mut over_room = false;
        let keep = made.is_none() || compute || {
            let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            let asked = self.asked.load(Ordering::Relaxed) != u64::MAX;
            for_earlier = !asked && self.wanted.load(Ordering::Relaxed);
            if for_earlier && guessed && !keep_all && !guess_fits(blob_bytes) {
                // Released as one nothing asked for: its blob is on disk.
                self.wanted.store(false, Ordering::Relaxed);
                for_earlier = false;
                over_room = true;
            }
            if !asked && !for_earlier && !keep_all {
                self.warmed.store(true, Ordering::Relaxed);
                self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
                if ahead && let Some(host) = made.take() {
                    aside = true;
                    over = pool_in(&mut queue, self, host, blob_bytes);
                }
            }
            asked || for_earlier || keep_all
        };
        drop(over);
        if keep {
            let kept = match (compute, for_earlier) {
                (true, _) => &KEPT_COMPUTE,
                (false, true) => &KEPT_EARLIER[0],
                (false, false) => &KEPT_FOR_DRAWS,
            };
            kept.fetch_add(u64::from(made.is_some()), Ordering::Relaxed);
            if for_earlier && made.is_some() {
                KEPT_EARLIER[1].fetch_add(blob_bytes, Ordering::Relaxed);
                if variant_ahead.is_some() {
                    VARIANTS[V_KEPT_BYTES].fetch_add(super::created::counted(blob_bytes), Ordering::Relaxed);
                } else if guessed {
                    SEEDED_N[S_KEPT].fetch_add(1, Ordering::Relaxed);
                    SEEDED_N[S_KEPT_BYTES].fetch_add(super::created::counted(blob_bytes), Ordering::Relaxed);
                }
            }
            variant_ahead_done(match (made.is_some(), for_earlier) {
                (false, _) => V_NONE,
                (true, true) => V_KEPT,
                // (A draw asked while it was being made, or every graphics
                // pipeline is kept: kept as its own.)
                (true, false) => V_ASKED,
            });
            self.blob_bytes.store(blob_bytes, Ordering::Relaxed);
            let _ = self.made.set(made);
            self.note_drawn();
        } else if !aside {
            RELEASED.fetch_add(1, Ordering::Relaxed);
            variant_ahead_done(if over_room { V_OVER } else { V_BLOB });
            if over_room && variant_ahead.is_none() {
                SEEDED_N[S_OVER].fetch_add(1, Ordering::Relaxed);
            }
            drop(made);
        }
        {
            let (lock, done) = &DONE;
            let _held = lock.lock().unwrap_or_else(|e| e.into_inner());
            done.notify_all();
        }
        #[cfg(feature = "diagnostics")]
        if let Some((count, first, last)) = self.dropped.lock().unwrap_or_else(|e| e.into_inner()).take() {
            tracing::debug!(
                count,
                first,
                last,
                shaders = %self.named(),
                "pipeline: made after draws or dispatches with it were dropped while it was being made"
            );
        }
    }

    /// Whether it is as a start leaves a graphics pipeline no draw has
    /// asked for: made once and released, its blob on disk, and neither
    /// queued nor kept aside since ([`predict`]).
    fn released_unasked(&self) -> bool {
        self.warmed.load(Ordering::Relaxed)
            && self.queue_state.load(Ordering::Relaxed) == NOT_QUEUED
            && self.asked.load(Ordering::Relaxed) == u64::MAX
            && !self.pooled.load(Ordering::Relaxed)
            && self.made.get().is_none()
    }

    /// Why it is not made at an ask, as [`KINDS_NAMED`] numbers it; read
    /// before the making.
    fn kind_now(&self) -> usize {
        let listed = self.listed.load(Ordering::Relaxed);
        match (self.base.is_some(), listed, self.warmed.load(Ordering::Relaxed)) {
            (true, false, _) if self.ahead_variant.load(Ordering::Relaxed) => KIND_QUAD_AHEAD,
            (true, false, _) => KIND_QUAD_NEW,
            (true, true, _) => KIND_QUAD_LISTED,
            (false, _, true) => KIND_RELEASED,
            (false, true, false) => KIND_LISTED_NOT_REACHED,
            (false, false, false) => KIND_CREATED_NOW,
        }
    }

    /// Whether a quad mask variant can be made at all: every program of the
    /// pipeline it is a variant of translates, its pixel program's code is
    /// not a replacement's (`Shader::quad_translated`: a replacement has no
    /// variant), and the host has not refused the pipeline itself. A
    /// pipeline with no pixel stage has one (`super::quad_mask_stage`).
    fn variant_possible(&self) -> bool {
        let Some(base) = &self.base else { return false };
        !matches!(base.made.get(), Some(None))
            && self.shaders.iter().all(|s| s.translated().is_some_and(|t| s.stage != "pixel" || !t.replaced))
    }

    /// Leaves a disk-warmed pipeline available to be queued by its first
    /// draw, unless it is kept (`keep_resident`, or wanted for the draws of
    /// earlier runs: [`want`]). An ask racing the warmup, and a [`want`],
    /// observe this change under QUEUE.
    pub(super) fn release_if_unasked(&self, keep_resident: bool) -> bool {
        if keep_resident {
            return false;
        }
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        if self.asked.load(Ordering::Relaxed) != u64::MAX || self.wanted.load(Ordering::Relaxed) {
            return false;
        }
        self.warmed.store(true, Ordering::Relaxed);
        self.queue_state.store(NOT_QUEUED, Ordering::Relaxed);
        true
    }

    pub(super) fn needs_blob_only(&self, keep_resident: bool) -> bool {
        !keep_resident && self.asked.load(Ordering::Relaxed) == u64::MAX
    }

    /// Whether it is a compute pipeline.
    fn computes(&self) -> bool {
        matches!(self.shaders.as_slice(), [only] if only.stage == "compute")
    }

    /// Lists it for the next start as one a draw asked for
    /// (`super::created::note_drawn`), once a run: a graphics pipeline that
    /// is made and asked for. Called where either became true ([`ready`],
    /// [`Pending::make`]). Nothing is listed where nothing is kept for it
    /// ([`keep_budget`]).
    fn note_drawn(&self) {
        if keep_budget() != 0
            && !self.computes()
            && self.asked.load(Ordering::Relaxed) != u64::MAX
            && matches!(self.made.get(), Some(Some(_)))
            && !self.drawn_noted.swap(true, Ordering::Relaxed)
        {
            super::created::note_drawn(&self.key, self.blob_bytes.load(Ordering::Relaxed));
        }
    }

    /// Whether what a draw or dispatch with it would have written can be
    /// lost for good when it is dropped ([`wait_lasting`]): a dispatch's
    /// results are read by later passes and frames, and the title's
    /// decoration bake draws its characters' skin once, while it loads.
    fn lasting(&self) -> bool {
        self.computes()
            || self.shaders.iter().any(|s| crate::draw::BAKE_PIXEL_SHADERS.contains(&s.hash.as_str()))
    }

    /// Its shaders with the title's names for them, from their containers
    /// (diagnostics).
    #[cfg(feature = "diagnostics")]
    fn named(&self) -> String {
        let named: Vec<String> = self
            .shaders
            .iter()
            .map(|s| format!("{} {} {}", s.stage, s.hash, entry_name(&s.container).unwrap_or("?")))
            .collect();
        named.join(", ")
    }
}

/// What identifies a title pipeline across runs: its shaders, by stage and
/// container hash, and all its graphics state holds.
pub(crate) fn key_of<'a>(shaders: impl Iterator<Item = (&'a str, &'a str)>, graphics: Option<&GraphicsState>) -> String {
    let mut key = blake3::Hasher::new();
    for (stage, hash) in shaders {
        key.update(stage.as_bytes());
        key.update(hash.as_bytes());
    }
    key.update(graphics.map(|g| g.describe()).unwrap_or_default().as_bytes());
    key.finalize().to_hex()[..32].to_owned()
}

/// The title's name of a shader (`PS_<name>_<hash>_Wrapped`), as its
/// container holds it (diagnostics).
#[cfg(feature = "diagnostics")]
fn entry_name(container: &[u8]) -> Option<&str> {
    const END: &[u8] = b"_Wrapped";
    let end = container.windows(END.len()).position(|w| w == END)? + END.len();
    let start = container[..end]
        .iter()
        .rposition(|b| !(b.is_ascii_alphanumeric() || *b == b'_'))
        .map_or(0, |i| i + 1);
    std::str::from_utf8(&container[start..end]).ok()
}

/// A draw or dispatch with `p` was dropped while it was being made
/// (diagnostics): its first such drop is said at once, with the shaders'
/// names; how many there were, and in which frames, when it is made. (The
/// frame lines' counts of drops by reason cover one second in five.)
#[cfg(feature = "diagnostics")]
pub(crate) fn note_dropped(p: &Pending) {
    let frame = crate::frame::current();
    let mut dropped = p.dropped.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((count, _, last)) = dropped.as_mut() {
        *count += 1;
        *last = frame;
        return;
    }
    *dropped = Some((1, frame, frame));
    drop(dropped);
    tracing::debug!(
        frame,
        lasting = p.lasting(),
        shaders = %p.named(),
        "pipeline: a draw or dispatch dropped while it is being made (the first with this pipeline)"
    );
}

/// Why a pipeline has no host pipeline (diagnostics): its shaders that do
/// not translate, else "refused" or "being made"; `None` if it has one.
#[cfg(feature = "diagnostics")]
pub(crate) fn missing(p: &Pending) -> Option<String> {
    match p.made.get() {
        Some(Some(_)) => None,
        None => Some("being made".into()),
        Some(None) => {
            let failed: Vec<String> = p
                .shaders
                .iter()
                .filter(|s| matches!(s.translated.get(), Some(None)))
                .map(|s| format!("{} {}", s.stage, s.hash))
                .collect();
            Some(if failed.is_empty() {
                format!("refused {:?}", p.shaders)
            } else {
                failed.join(" + ")
            })
        }
    }
}

static KEEP_GRAPHICS_PIPELINES: OnceLock<bool> = OnceLock::new();

// The resident gameplay run reached about 65 GiB of process private commit.
// Warn about comparable workloads at startup without imposing a hard limit.
const STARTUP_COMMIT_HEADROOM_BYTES: u64 = 64 << 30;
const LOW_COMMIT_HEADROOM_BYTES: u64 = 8 << 30;
const COMMIT_SAMPLE_INTERVAL: Duration = Duration::from_secs(30);

/// Upstream's switch for what it keeps of `drawn-pipelines.txt`
/// (`LARP_KEEP_DRAWN_PIPELINES`, on unless `0`, `off`, `false` or `no`).
/// Here that list is kept within [`keep_budget`], which this switch turns
/// to none as `LARP_PIPELINE_KEEP_MB=0` does.
fn parse_keep_drawn_pipelines(value: Option<&str>) -> bool {
    !value.is_some_and(|v| {
        matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no")
    })
}

/// Sets the startup policy before any host pipelines are created.
pub fn configure_graphics_pipeline_residency(keep: bool) {
    if KEEP_GRAPHICS_PIPELINES.set(keep).is_ok() {
        tracing::info!(keep_graphics_pipelines = keep, "pipelines: graphics pipeline residency");
        if keep {
            if let Some(commit) = SystemCommit::sample() {
                commit.report(STARTUP_COMMIT_HEADROOM_BYTES, "startup");
            } else {
                tracing::warn!("resident graphics pipelines: could not read Windows system commit");
            }
        }
    }
}

fn keep_graphics_pipelines() -> bool {
    KEEP_GRAPHICS_PIPELINES.get().copied().unwrap_or(false)
}

struct SystemCommit {
    used: u64,
    limit: u64,
}

impl SystemCommit {
    fn sample() -> Option<Self> {
        use windows_sys::Win32::System::ProcessStatus::{K32GetPerformanceInfo, PERFORMANCE_INFORMATION};
        let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
        let mut info = PERFORMANCE_INFORMATION {
            cb: size,
            ..Default::default()
        };
        // SAFETY: the buffer and its size describe a writable PERFORMANCE_INFORMATION.
        if unsafe { K32GetPerformanceInfo(&mut info, size) } == 0 || info.PageSize == 0 || info.CommitLimit == 0 {
            return None;
        }
        Some(Self {
            used: (info.CommitTotal as u64).saturating_mul(info.PageSize as u64),
            limit: (info.CommitLimit as u64).saturating_mul(info.PageSize as u64),
        })
    }

    fn headroom(&self) -> u64 {
        self.limit.saturating_sub(self.used)
    }

    fn report(&self, threshold: u64, phase: &str) {
        let used_mib = self.used >> 20;
        let limit_mib = self.limit >> 20;
        let headroom_mib = self.headroom() >> 20;
        if self.headroom() < threshold {
            tracing::warn!(
                phase, used_mib, limit_mib, headroom_mib,
                warning_below_mib = threshold >> 20,
                "resident graphics pipelines: Windows commit headroom is low. Close other apps, check the Windows page file, or disable pipeline retention and restart."
            );
        } else {
            tracing::info!(phase, used_mib, limit_mib, headroom_mib, "resident graphics pipelines: Windows system commit");
        }
    }
}

/// Graphics pipelines kept for draws, including those retained at warmup, compute
/// pipelines (all kept), and the graphics pipelines released as soon as
/// made because nothing had asked ([`Pending::make`]).
static KEPT_FOR_DRAWS: AtomicU64 = AtomicU64::new(0);
/// Graphics pipelines kept with no draw of this run asking yet, for the
/// draws of earlier runs ([`want`]), and the bytes of their blobs.
static KEPT_EARLIER: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static KEPT_COMPUTE: AtomicU64 = AtomicU64::new(0);
static RELEASED: AtomicU64 = AtomicU64::new(0);

/// Signalled whenever a worker has made a pipeline.
static DONE: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

/// Waiting allowed per title frame, over all threads.
const WAIT_BUDGET: Duration = Duration::from_millis(500);

/// Pipelines queued and not made yet.
static WAITING: AtomicU64 = AtomicU64::new(0);

/// Pipelines queued and not made yet (for the frame line).
pub(crate) fn waiting() -> u64 {
    WAITING.load(Ordering::Relaxed)
}

/// The host pipeline if it is made (or is made within the frame's budget);
/// queues it on first use.
pub(crate) fn ready(p: &Arc<Pending>) -> Option<&HostPipeline> {
    let frame = crate::frame::current();
    let first = p.asked.load(Ordering::Relaxed) == u64::MAX
        && p.asked.compare_exchange(u64::MAX, frame, Ordering::Relaxed, Ordering::Relaxed).is_ok();
    if first && let Some(base) = &p.base {
        // The next start makes the variant with its pipeline ([`listed`]).
        super::created::note_quad(&base.key);
        let found = matches!(p.made.get(), Some(Some(_)));
        if p.ahead_variant.load(Ordering::Relaxed) {
            VARIANTS[if found { V_FOUND } else { V_AT_ASK }].fetch_add(1, Ordering::Relaxed);
            if found {
                let bytes = super::created::counted(p.blob_bytes.load(Ordering::Relaxed));
                VARIANTS[V_FOUND_BYTES].fetch_add(bytes, Ordering::Relaxed);
            }
        } else if !p.listed.load(Ordering::Relaxed) {
            VARIANTS[V_MISS].fetch_add(1, Ordering::Relaxed);
        }
    } else if first && p.guessed.load(Ordering::Relaxed) && matches!(p.made.get(), Some(Some(_))) {
        SEEDED_N[S_FOUND].fetch_add(1, Ordering::Relaxed);
    }
    if p.pooled.load(Ordering::Relaxed) && p.made.get().is_none() {
        adopt(p);
    }
    if first && !p.computes() {
        FIRST_ASKS[usize::from(p.made.get().is_some())].fetch_add(1, Ordering::Relaxed);
        if ahead_on() && !holding_input() {
            if p.made.get().is_none()
                && p.queue_state.load(Ordering::Relaxed) == MAKING
                && let Some(by) = p.ahead_by.load(Ordering::Relaxed).checked_sub(1)
            {
                AHEAD_N[usize::from(by)][A_MET].fetch_add(1, Ordering::Relaxed);
            }
            predict(p);
        }
    }
    if p.made.get().is_none() && p.base.is_some() && !quad_waits() && !p.lasting() {
        // Its draws run whole with the pipeline it is a variant of until
        // a worker has made it (`crate::draw::State::quad_pipeline`).
        start(p, REQUESTED);
        if first {
            QUAD_NOT_WAITED.fetch_add(1, Ordering::Relaxed);
        }
        return None;
    }
    if p.made.get().is_none() {
        let began = Instant::now();
        start(p, REQUESTED);
        match budgeted_wait(
            p.lasting(),
            p.base.is_some(),
            p.dropped_once.load(Ordering::Relaxed),
            pipeline_wait_budget(),
        ) {
            BudgetedWait::SkipQuadVariant => {
                // `quad_mask` variant: `draw::State::quad_pipeline` seamlessly falls
                // back to the already-compiled `base` pipeline while workers compile
                // this variant in the background. Spend 0 ms of the frame's wait
                // budget so normal pipelines keep the full budget.
            }
            BudgetedWait::Wait(budget) => {
                wait_budgeted(p, frame, budget);
                if p.made.get().is_none() {
                    // This pipeline has now lost a draw to the budget once;
                    // the next ask waits in full (below), so an unknown
                    // one-time draw can only be lost once, never forever.
                    p.dropped_once.store(true, Ordering::Relaxed);
                }
            }
            BudgetedWait::DefaultPath => {
                if waits_for_all() {
                    wait_for(p, frame);
                } else {
                    wait(p, frame);
                    if p.made.get().is_none() && p.lasting() && p.asked.load(Ordering::Relaxed) == frame {
                        wait_lasting(p, frame);
                    }
                }
            }
        }
        let us = began.elapsed().as_micros() as u64;
        ASK_WAITS[0].fetch_add(1, Ordering::Relaxed);
        ASK_WAITS[1].fetch_add(us, Ordering::Relaxed);
        ASK_WAITS[2].fetch_max(us, Ordering::Relaxed);
    }
    if first {
        p.note_drawn();
    }
    p.made.get()?.as_ref()
}

/// Whether a draw whose quad mask variant is not made waits for it, as
/// for any pipeline: `LARP_PIPELINE_QUAD_WAIT`, on unless `0` or `off`.
/// Off, the variant is left to a worker and the draws run whole with the
/// pipeline it is a variant of meanwhile, the pixels the mask leaves out
/// drawn too: what a draw does while its variant cannot be made, for the
/// frames the making takes. A variant is known only at its draw
/// (`super::created::note_quad`), so its first ask in any run compiles it
/// with the frame standing: one session's 24 pipelines compiled in play
/// took 18.1 s of its title threads, the longest 2.2 s.
fn quad_waits() -> bool {
    #[cfg(test)]
    match QUAD_WAIT_IN_TEST.load(Ordering::Relaxed) {
        0 => {}
        set => return set == 2,
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = parse_quad_wait(std::env::var("LARP_PIPELINE_QUAD_WAIT").ok().as_deref());
        if !on {
            tracing::info!(
                "pipelines: a draw does not wait for its quad mask variant, it runs whole until a worker has made it \
                 (LARP_PIPELINE_QUAD_WAIT=0)"
            );
        }
        on
    })
}

fn parse_quad_wait(raw: Option<&str>) -> bool {
    !raw.map(str::trim).is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("off"))
}

/// A test's word in place of the switch (1 off, 2 on).
#[cfg(test)]
static QUAD_WAIT_IN_TEST: AtomicU8 = AtomicU8::new(0);

/// Quad mask variants whose first ask was not waited for ([`quad_waits`]).
static QUAD_NOT_WAITED: AtomicU64 = AtomicU64::new(0);

/// The first asks for graphics pipelines by this run's draws: those that
/// found none made (made then, by the asking thread or a worker), and
/// those that found theirs made (kept from the start, [`want`]).
static FIRST_ASKS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The asks, of draws and dispatches, that found their pipeline not made
/// and waited or made it ([`ready`]): how many, their microseconds, and the
/// longest.
static ASK_WAITS: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

/// The run's line of what its draws and dispatches found when they asked
/// for their pipelines, so far: said when the lists are saved and at the
/// end (`super::blobs`), if it changed. Two runs of the same scene with
/// `LARP_PIPELINE_KEEP_MB` at 0 and not are compared by it, and with
/// `LARP_PIPELINE_AHEAD` at 0 and not; the lines after it say where the
/// makings left to the title's threads went ([`say_made_here`]) and what
/// the making ahead found ([`say_ahead`]).
pub(crate) fn say_asks() {
    static SAID: Mutex<[u64; 6]> = Mutex::new([0; 6]);
    let now = [
        FIRST_ASKS[0].load(Ordering::Relaxed),
        FIRST_ASKS[1].load(Ordering::Relaxed),
        ASK_WAITS[0].load(Ordering::Relaxed),
        HERE_IN_PLAY.iter().map(|n| n[0].load(Ordering::Relaxed)).sum(),
        AHEAD_N.iter().map(|n| n[A_MADE].load(Ordering::Relaxed) + n[A_LET_GO].load(Ordering::Relaxed)).sum(),
        VARIANTS.iter().chain(&SEEDED_N).map(|n| n.load(Ordering::Relaxed)).sum(),
    ];
    {
        let mut said = SAID.lock().unwrap_or_else(|e| e.into_inner());
        if *said == now {
            return;
        }
        *said = now;
    }
    tracing::info!(
        "pipelines asked for by draws and dispatches this run: first asks for graphics pipelines that found theirs \
         made {} and not made {}; asks that waited for a pipeline or made it {}, {:.1} ms in all, the longest {:.1} ms; \
         kept from the start for the draws of earlier runs {} ({} MB of blobs, LARP_PIPELINE_KEEP_MB {})",
        now[1],
        now[0],
        now[2],
        ASK_WAITS[1].load(Ordering::Relaxed) as f64 / 1e3,
        ASK_WAITS[2].load(Ordering::Relaxed) as f64 / 1e3,
        KEPT_EARLIER[0].load(Ordering::Relaxed),
        KEPT_EARLIER[1].load(Ordering::Relaxed) >> 20,
        keep_budget() >> 20,
    );
    say_made_here();
    if ahead_on() {
        say_ahead();
    }
    if now[5] != 0 {
        say_guessed();
    }
}

/// What the blobs of the graphics pipelines kept from the start for the
/// draws of earlier runs may take together, in bytes
/// (`LARP_PIPELINE_KEEP_MB`, [`KEEP_MB`] unless set; 0: none is kept and
/// none is listed, as before). A pipeline kept alive holds about its
/// blob's bytes on the host's side (the module comment's 11.7 GB for
/// 95,000).
fn keep_budget() -> u64 {
    static BYTES: OnceLock<u64> = OnceLock::new();
    *BYTES.get_or_init(|| {
        if parse_keep_drawn_pipelines(std::env::var("LARP_KEEP_DRAWN_PIPELINES").ok().as_deref()) {
            parse_keep_budget(std::env::var("LARP_PIPELINE_KEEP_MB").ok().as_deref())
        } else {
            0
        }
    })
}

fn parse_keep_budget(raw: Option<&str>) -> u64 {
    raw.and_then(|mb| mb.trim().parse::<u64>().ok()).unwrap_or(KEEP_MB).saturating_mul(1 << 20)
}

/// [`keep_budget`] unless set: at the 123 KB each of the 95,000 held on
/// average, some 4,000 pipelines, the few thousand a session draws with
/// (the module comment's numbers; how many fit is in the start's line).
const KEEP_MB: u64 = 512;

/// `p` is one of the graphics pipelines the next draws are expected to ask
/// for (a draw of an earlier run did, [`listed`]): it is made at the start
/// and kept, not released for its first draw to make again
/// ([`Pending::make`]). One made and released before this was said is
/// queued again, to be made from its blob by a worker.
fn want(p: &Arc<Pending>) {
    let again = {
        // Under the queue's lock, where a worker decides to release.
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        p.wanted.store(true, Ordering::Relaxed);
        p.warmed.load(Ordering::Relaxed)
            && p.queue_state.load(Ordering::Relaxed) == NOT_QUEUED
            && p.made.get().is_none()
    };
    if again && super::skipped_shader(&p.shaders).is_none() {
        start(p, QUEUED);
    }
}

/// Whether the quad mask variants of the graphics pipelines a start keeps
/// ([`want`]) are made at the start too, though no draw of any run asked
/// for them ([`at_start`]): `LARP_PIPELINE_VARIANTS_AHEAD`.
///
/// The title names a variant only at the draw that leaves out pixels of
/// its quads (`crate::draw::State::quad_pipeline`), so the first such draw
/// with a pipeline, in any run, has the variant's pixel program translated
/// and the pipeline compiled with the frame standing: one session's 24
/// pipelines compiled in play took 18.1 s of its title threads, the
/// longest 2.2 s, 3.3 s of it translating. A variant made here is the one
/// that ask would make: the same key ([`quad_key`]), so the same
/// [`Pending`] ([`shared`]), made by the same call ([`Pending::make`]).
///
/// Off unless asked for. Two sessions with it on found almost none of what it
/// made: 13 first asks of 2,017 kept on the RTX 5070 Ti (148 MB of blobs) and 2
/// of 1,998 on the RX 9060 XT (215 MB, 236 s of the workers at the start),
/// while the variants those sessions did compile in play, 7 and 6, were all of
/// pipelines no run had drawn with: none it could have made.
///
/// - `1`: made by the workers while the title is held at its menu
///   (counted in the progress shown there), and kept alive within what the
///   list of earlier runs' draws leaves of [`keep_budget`]
///   ([`GUESS_ROOM`]); past that room, made for its blob and released, as
///   any pipeline nothing asked for, and then not made at all at the starts
///   that find the blob.
/// - `blob`: none is kept alive; all are made for their blobs.
/// - unset, `0` or `off`: none is made before its draw, as before.
///
/// Off too where nothing is kept ([`keep_budget`] 0: there are no kept
/// pipelines to make the variants of) and without blobs
/// (`LARP_PIPELINE_BLOBS=0`: every start would compile them all anew).
fn variants_ahead() -> u8 {
    #[cfg(test)]
    match VARIANTS_IN_TEST.load(Ordering::Relaxed) {
        0 => {}
        set => return set - 1,
    }
    static MODE: OnceLock<u8> = OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = if keep_budget() != 0 && super::blobs::blobs_on() {
            parse_variants_ahead(std::env::var("LARP_PIPELINE_VARIANTS_AHEAD").ok().as_deref())
        } else {
            VARIANTS_OFF
        };
        tracing::info!(
            mode = ["off", "kept within the room", "for their blobs only"][usize::from(mode)],
            "pipelines: the quad mask variants of the pipelines kept from the start are made at the start too \
             (LARP_PIPELINE_VARIANTS_AHEAD; not with LARP_PIPELINE_KEEP_MB=0 or LARP_PIPELINE_BLOBS=0)"
        );
        mode
    })
}

const VARIANTS_OFF: u8 = 0;
const VARIANTS_KEPT: u8 = 1;
const VARIANTS_BLOB: u8 = 2;

fn parse_variants_ahead(raw: Option<&str>) -> u8 {
    match raw.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("0" | "off") => VARIANTS_OFF,
        Some("blob" | "blobs") => VARIANTS_BLOB,
        Some(_) => VARIANTS_KEPT,
    }
}

/// A test's word in place of the switch (1 + the mode).
#[cfg(test)]
static VARIANTS_IN_TEST: AtomicU8 = AtomicU8::new(0);

/// The quad mask variants made ahead at the start ([`at_start`]): queued;
/// then what became of each a worker reached with nothing asking yet (kept
/// alive, and the bytes those count as; made for its blob and released;
/// not made, its blob on disk; made and released, past [`GUESS_ROOM`];
/// none to make, [`Pending::variant_possible`] or the host's refusal; a
/// draw asked for it meanwhile), and the workers' microseconds for them.
/// And the first asks for a variant by this run's draws: for one kept
/// alive (and the bytes those count as), for one made ahead and not kept
/// (made then, from its blob), and for one of no list that no start made
/// ahead (of a pipeline not kept, or with the switch off: made then).
static VARIANTS: [AtomicU64; 13] = [const { AtomicU64::new(0) }; 13];
const V_QUEUED: usize = 0;
const V_KEPT: usize = 1;
const V_KEPT_BYTES: usize = 2;
const V_BLOB: usize = 3;
const V_PASSED: usize = 4;
const V_OVER: usize = 5;
const V_NONE: usize = 6;
const V_ASKED: usize = 7;
const V_US: usize = 8;
const V_FOUND: usize = 9;
const V_FOUND_BYTES: usize = 10;
const V_AT_ASK: usize = 11;
const V_MISS: usize = 12;

/// The pipelines only the seed list names (`super::created::seed`) that a
/// start kept, and the bytes they count as; those made and released, past
/// [`GUESS_ROOM`]; and the first asks that found theirs kept.
static SEEDED_N: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
const S_KEPT: usize = 0;
const S_KEPT_BYTES: usize = 1;
const S_OVER: usize = 2;
const S_FOUND: usize = 3;

/// What the pipelines kept from the start on a guess may count as
/// together, in bytes of their blobs ([`Pending::guessed`]: the variants
/// made ahead and those only the seed list names): what the list of this
/// install's own earlier runs leaves of [`keep_budget`] ([`listed`]). And
/// what those kept count as so far. Both under the queue's lock.
static GUESS_ROOM: AtomicU64 = AtomicU64::new(u64::MAX);
static GUESSED_BYTES: AtomicU64 = AtomicU64::new(0);

/// Whether one kept on a guess, made with a blob of `blob_bytes`, is within
/// [`GUESS_ROOM`] with those kept so far, and counted among them if so.
/// Which are kept is chosen at the start by sizes that are estimates (a
/// variant's by its pipeline's blob, a seeded pipeline's by another PC's
/// blob: [`listed`]); this is by the blob each was made with. Called under
/// the queue's lock.
fn guess_fits(blob_bytes: u64) -> bool {
    let with = GUESSED_BYTES.load(Ordering::Relaxed).saturating_add(super::created::counted(blob_bytes));
    let fits = with <= GUESS_ROOM.load(Ordering::Relaxed);
    if fits {
        GUESSED_BYTES.store(with, Ordering::Relaxed);
    }
    fits
}

/// The run's line of the pipelines kept from the start on a guess, so far:
/// the quad mask variants made ahead ([`variants_ahead`]) and the pipelines
/// of the seed list. Said with [`say_asks`].
fn say_guessed() {
    let v = |i: usize| VARIANTS[i].load(Ordering::Relaxed);
    let s = |i: usize| SEEDED_N[i].load(Ordering::Relaxed);
    let room = match GUESS_ROOM.load(Ordering::Relaxed) {
        u64::MAX => keep_budget(),
        room => room,
    };
    tracing::info!(
        "quad mask variants made at the start for the pipelines kept from it, with no draw asking yet \
         (LARP_PIPELINE_VARIANTS_AHEAD), this run:\n  queued {}; kept {} ({} MB of blobs), made for their blob and \
         released {}, not made with their blob on disk {}, made and released past the room {}, none to make (a \
         replaced or untranslated pixel program, or refused by the host) {}, asked for by a draw meanwhile {}; the \
         workers' {:.1} ms\n  first asks for a variant: found theirs kept {} ({} MB), made theirs then from the blob \
         made ahead {}, of no list and none made ahead (misses, made then) {}; kept and not asked for yet {} ({} \
         MB)\n  pipelines only the seed list names (LARP_PIPELINE_SEED): kept {} ({} MB), made and released past the \
         room {}, first asks that found theirs kept {}\n  room for both beside the list of this install's own runs \
         {} MB, {} MB of it taken",
        v(V_QUEUED),
        v(V_KEPT),
        v(V_KEPT_BYTES) >> 20,
        v(V_BLOB),
        v(V_PASSED),
        v(V_OVER),
        v(V_NONE),
        v(V_ASKED),
        v(V_US) as f64 / 1e3,
        v(V_FOUND),
        v(V_FOUND_BYTES) >> 20,
        v(V_AT_ASK),
        v(V_MISS),
        v(V_KEPT).saturating_sub(v(V_FOUND)),
        v(V_KEPT_BYTES).saturating_sub(v(V_FOUND_BYTES)) >> 20,
        s(S_KEPT),
        s(S_KEPT_BYTES) >> 20,
        s(S_OVER),
        s(S_FOUND),
        room >> 20,
        GUESSED_BYTES.load(Ordering::Relaxed) >> 20,
    );
}

/// Whether released graphics pipelines are made ahead of their first draw
/// ([`predict`]): `LARP_PIPELINE_AHEAD`, on with `1` or `on` only (two
/// sessions with the title: 12 of 2,510 and 1 of 2,419 first asks found
/// theirs made ahead, for some 200 MB kept aside), and off
/// where nothing is kept ([`keep_budget`] 0: what is made ahead is kept
/// within that budget) and where no blobs are (`LARP_PIPELINE_BLOBS=0`:
/// each made ahead would be a compile, tenths of a second to seconds of a
/// worker, for a guess). Off, no pipeline is placed, expected or made
/// ahead: a released one is made by the thread whose draw asks, as before.
fn ahead_on() -> bool {
    #[cfg(test)]
    match AHEAD_IN_TEST.load(Ordering::Relaxed) {
        0 => {}
        set => return set == 2,
    }
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = keep_budget() != 0
            && super::blobs::blobs_on()
            && parse_ahead(std::env::var("LARP_PIPELINE_AHEAD").ok().as_deref());
        tracing::info!(
            on,
            "pipelines: released graphics pipelines are made ahead of their first draw by the workers \
             (LARP_PIPELINE_AHEAD; not with LARP_PIPELINE_KEEP_MB=0 or LARP_PIPELINE_BLOBS=0)"
        );
        on
    })
}

fn parse_ahead(raw: Option<&str>) -> bool {
    raw.map(str::trim).is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("on"))
}

/// A test's word in place of the switch (1 off, 2 on).
#[cfg(test)]
static AHEAD_IN_TEST: AtomicU8 = AtomicU8::new(0);

/// What those made ahead and not asked for yet may count as together, in
/// bytes ([`ahead_room`]); `u64::MAX` until a start's list has said what it
/// took ([`listed`]).
static AHEAD_ROOM: AtomicU64 = AtomicU64::new(u64::MAX);

/// What the pipelines made ahead and asked for by nothing yet may hold
/// together, in bytes of their blobs: what the list of earlier runs' draws
/// left of [`keep_budget`], so the two kinds kept with no draw of this run
/// asking are within that one budget together. The list is given seven
/// eighths at most ([`listed`]), so this is never under an eighth: 64 MB of
/// the 512, some 500 pipelines of 123 KB, more than ten first asks' worth
/// ([`NEAR`], [`FAMILY_MOST`]).
fn ahead_room() -> u64 {
    match AHEAD_ROOM.load(Ordering::Relaxed) {
        u64::MAX => keep_budget(),
        room => room,
    }
}

/// The predictors, as the counts and [`Pending::ahead_by`] number them.
const BY: [&str; 2] = ["created next to one asked for", "sharing a shader with one asked for"];
const BY_ORDER: usize = 0;
const BY_SHADER: usize = 1;

/// How far on each side of a pipeline in the title's order of creation
/// those made ahead with it lie. The title creates every permutation of a
/// material (`super::created`): what it creates one after another is
/// expected to be one material's passes and states. Not measured with the
/// title: [`say_ahead`]'s counts are what to set it by.
const NEAR: usize = 4;

/// The most pipelines of one shader for them to be made ahead when one is
/// asked for: a shader of more (a depth-only pixel program, a mesh program
/// of every material) says nothing of which comes next.
const FAMILY_MOST: usize = 12;

/// The most waiting to be made ahead at once: past it none is queued, the
/// draws they were expected for would come before the workers do.
const AHEAD_WAITING_MOST: usize = 64;

/// A predictor is passed over once this many of its pipelines were let go
/// unasked and fewer than one in [`USELESS_ONE_IN`] of those it had made
/// were asked for: the workers' time and the reads of the blobs are for
/// nothing then.
const USELESS_FROM: u64 = 512;
const USELESS_ONE_IN: u64 = 8;

/// Per predictor ([`BY`]): pipelines queued to be made ahead; made by a
/// worker and kept aside; first asks that found theirs kept aside; first
/// asks that found a worker making theirs; those let go unasked for the
/// room ([`pool_in`]), and their bytes.
static AHEAD_N: [[AtomicU64; 6]; 2] = [const { [const { AtomicU64::new(0) }; 6] }; 2];
const A_QUEUED: usize = 0;
const A_MADE: usize = 1;
const A_HIT: usize = 2;
const A_MET: usize = 3;
const A_LET_GO: usize = 4;
const A_LET_GO_BYTES: usize = 5;
/// Pipelines expected and not queued, the workers had [`AHEAD_WAITING_MOST`] waiting.
static AHEAD_NOT_QUEUED: AtomicU64 = AtomicU64::new(0);

/// The graphics pipelines by where the title creates them and by their
/// shaders, for [`predict`]: the listed creations of earlier runs in the
/// list's order and this run's in theirs, and those of each shader (by its
/// container's hash).
#[derive(Default)]
struct Kin {
    order: [Vec<Arc<Pending>>; 2],
    by_shader: HashMap<u64, Vec<Arc<Pending>>>,
}

static KIN: Mutex<Option<Kin>> = Mutex::new(None);

/// `p` is the next of the listed creations (`which` 0) or of this run's
/// (1): where [`predict`] finds it and its neighbours.
fn placed(p: &Arc<Pending>, which: usize) {
    if p.graphics.is_none() || !ahead_on() {
        return;
    }
    let mut kin = KIN.lock().unwrap_or_else(|e| e.into_inner());
    let kin = kin.get_or_insert_with(Kin::default);
    if p.order[which].load(Ordering::Relaxed) != u32::MAX {
        return;
    }
    if p.order[1 - which].load(Ordering::Relaxed) == u32::MAX {
        for key in p.shaders.iter().filter_map(|s| u64::from_str_radix(&s.hash, 16).ok()) {
            kin.by_shader.entry(key).or_default().push(p.clone());
        }
    }
    p.order[which].store(kin.order[which].len() as u32, Ordering::Relaxed);
    kin.order[which].push(p.clone());
}

/// Whether `by` is still asked ([`USELESS_FROM`]); said once when not.
fn predicts(by: usize) -> bool {
    let n = |i: usize| AHEAD_N[by][i].load(Ordering::Relaxed);
    let (let_go, asked) = (n(A_LET_GO), n(A_HIT) + n(A_MET));
    if let_go < USELESS_FROM || asked * USELESS_ONE_IN >= n(A_MADE) {
        return true;
    }
    static SAID: [AtomicBool; 2] = [const { AtomicBool::new(false) }; 2];
    if !SAID[by].swap(true, Ordering::Relaxed) {
        tracing::info!(
            "pipelines made ahead: no more of those {}: of {} made, {} were asked for and {} let go unasked",
            BY[by],
            n(A_MADE),
            asked,
            let_go,
        );
    }
    false
}

/// A draw first asked for the graphics pipeline `p`: the released
/// pipelines the next draws are expected to ask for are queued for the
/// workers, behind those asked for and ahead of all else, to be made and
/// kept aside ([`pool_in`]).
///
/// What the title says before a draw is little. It binds a pipeline as it
/// records the draw with it, on the same thread, so a list's pipelines are
/// not known before the thread stands at each in turn; and it never says
/// which of its creations a place draws with (`super::created`). Its
/// creations themselves are what there is: every permutation of a
/// material, one after another. So two predictors, each counted on its own
/// ([`say_ahead`]): those created within [`NEAR`] of `p`, and those that
/// share a shader with `p` where the shader has [`FAMILY_MOST`] at most.
/// Neither is measured with the title; a predictor whose pipelines go
/// unasked is passed over ([`predicts`]).
///
/// The workers are below the title's threads' priority in play, and as
/// many as outside the hold ([`worker_count`]); 30 pipelines at most are
/// queued for one ask, and none past [`AHEAD_WAITING_MOST`] waiting.
fn predict(p: &Arc<Pending>) {
    let mut picked: Vec<(Arc<Pending>, usize)> = Vec::new();
    {
        let kin = KIN.lock().unwrap_or_else(|e| e.into_inner());
        let Some(kin) = kin.as_ref() else { return };
        let mut pick = |q: &Arc<Pending>, by: usize| {
            if !Arc::ptr_eq(q, p) && q.released_unasked() && !picked.iter().any(|(had, _)| Arc::ptr_eq(had, q)) {
                picked.push((q.clone(), by));
            }
        };
        // Where this run's creations have it, else the list's.
        let at = [1, 0].into_iter().find_map(|which| {
            let at = p.order[which].load(Ordering::Relaxed);
            (at != u32::MAX).then_some((&kin.order[which], at as usize))
        });
        if let Some((order, at)) = at
            && predicts(BY_ORDER)
        {
            for q in &order[at.saturating_sub(NEAR)..(at + NEAR + 1).min(order.len())] {
                pick(q, BY_ORDER);
            }
        }
        if predicts(BY_SHADER) {
            for key in p.shaders.iter().filter_map(|s| u64::from_str_radix(&s.hash, 16).ok()) {
                if let Some(family) = kin.by_shader.get(&key)
                    && family.len() <= FAMILY_MOST
                {
                    family.iter().for_each(|q| pick(q, BY_SHADER));
                }
            }
        }
    }
    if picked.is_empty() || !workers() {
        return;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    for (q, by) in picked {
        // (Under the lock now: an ask or another's expecting it came first.)
        if !q.released_unasked() {
            continue;
        }
        if queue.ahead.len() >= AHEAD_WAITING_MOST {
            AHEAD_NOT_QUEUED.fetch_add(1, Ordering::Relaxed);
            continue;
        }
        q.ahead_by.store(by as u8 + 1, Ordering::Relaxed);
        q.queue_state.store(AHEAD, Ordering::Relaxed);
        queue.ahead.push_back(q);
        AHEAD_N[by][A_QUEUED].fetch_add(1, Ordering::Relaxed);
        AVAILABLE.notify_one();
    }
}

/// Keeps `host`, made ahead for `p` with nothing asking yet, aside for the
/// draw to come ([`adopt`]), and returns those so kept longest that are let
/// go for it, for the caller to release outside the queue's lock: what is
/// kept aside stays within [`ahead_room`], `host` itself included.
///
/// One let go stands as released again: its first draw makes it, as it
/// would have, or it is expected again and made ahead again.
fn pool_in(queue: &mut Queue, p: &Arc<Pending>, host: HostPipeline, blob_bytes: u64) -> Vec<HostPipeline> {
    let by = usize::from(p.ahead_by.load(Ordering::Relaxed).saturating_sub(1));
    *p.ahead_made.lock().unwrap_or_else(|e| e.into_inner()) = Some((host, blob_bytes));
    p.pooled.store(true, Ordering::Relaxed);
    queue.pool.push_back(p.clone());
    queue.pool_bytes += super::created::counted(blob_bytes);
    AHEAD_N[by][A_MADE].fetch_add(1, Ordering::Relaxed);
    let room = ahead_room();
    let mut over = Vec::new();
    while queue.pool_bytes > room
        && let Some(oldest) = queue.pool.pop_front()
    {
        let Some((host, blob_bytes)) = oldest.ahead_made.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            continue;
        };
        oldest.pooled.store(false, Ordering::Relaxed);
        let counted = super::created::counted(blob_bytes);
        queue.pool_bytes = queue.pool_bytes.saturating_sub(counted);
        let by = usize::from(oldest.ahead_by.load(Ordering::Relaxed).saturating_sub(1));
        AHEAD_N[by][A_LET_GO].fetch_add(1, Ordering::Relaxed);
        AHEAD_N[by][A_LET_GO_BYTES].fetch_add(counted, Ordering::Relaxed);
        over.push(host);
    }
    over
}

/// A draw asks for `p`, which was made ahead and kept aside ([`pool_in`]):
/// it is `p`'s host pipeline from now on, kept as one a draw's ask had made.
fn adopt(p: &Arc<Pending>) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    adopt_in(&mut queue, p);
}

/// [`adopt`], under the queue's lock.
fn adopt_in(queue: &mut Queue, p: &Arc<Pending>) {
    let Some((host, blob_bytes)) = p.ahead_made.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    p.pooled.store(false, Ordering::Relaxed);
    queue.pool.retain(|q| !Arc::ptr_eq(q, p));
    queue.pool_bytes = queue.pool_bytes.saturating_sub(super::created::counted(blob_bytes));
    p.blob_bytes.store(blob_bytes, Ordering::Relaxed);
    if p.made.set(Some(host)).is_ok() {
        KEPT_FOR_DRAWS.fetch_add(1, Ordering::Relaxed);
        let by = usize::from(p.ahead_by.load(Ordering::Relaxed).saturating_sub(1));
        AHEAD_N[by][A_HIT].fetch_add(1, Ordering::Relaxed);
    }
}

/// The run's line of the pipelines made ahead ([`predict`]), so far, and
/// of the makings left to the title's threads in play: said with
/// [`say_asks`].
fn say_ahead() {
    let (kept, kept_bytes) = {
        let queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        (queue.pool.len(), queue.pool_bytes)
    };
    let by = |by: usize| {
        let n = |i: usize| AHEAD_N[by][i].load(Ordering::Relaxed);
        format!(
            "{}: queued {}, made by a worker and kept aside {}, of them found by their first ask {}, first asks that \
             found a worker making theirs {}, let go unasked for the room {} ({} MB)",
            BY[by],
            n(A_QUEUED),
            n(A_MADE),
            n(A_HIT),
            n(A_MET),
            n(A_LET_GO),
            n(A_LET_GO_BYTES) >> 20,
        )
    };
    tracing::info!(
        "pipelines made ahead of their first draw this run (LARP_PIPELINE_AHEAD), by why they were expected:\n  {}\n  \
         {}\n  kept aside unasked now {} ({} MB of blobs, room {} MB); expected and not queued, the workers had {} \
         waiting: {}",
        by(BY_ORDER),
        by(BY_SHADER),
        kept,
        kept_bytes >> 20,
        ahead_room() >> 20,
        AHEAD_WAITING_MOST,
        AHEAD_NOT_QUEUED.load(Ordering::Relaxed),
    );
}

/// The run's line of the pipelines the title's threads made themselves in
/// play ([`make_here`]), so far: by what the blobs had for them, and where
/// their time went. Said with [`say_asks`].
fn say_made_here() {
    let ms = |us: &AtomicU64| us.load(Ordering::Relaxed) as f64 / 1e3;
    let by_how: Vec<String> = super::blobs::HOWS
        .iter()
        .zip(&HERE_IN_PLAY)
        .map(|(how, n)| {
            format!("{how} {} in {:.1} ms, longest {:.1} ms", n[0].load(Ordering::Relaxed), ms(&n[1]), ms(&n[2]))
        })
        .collect();
    let all: f64 = HERE_IN_PLAY.iter().map(|n| ms(&n[1])).sum();
    let timed: f64 = HERE_PARTS.iter().flatten().map(ms).sum();
    let parts = |of: &[AtomicU64]| -> String {
        let parts: Vec<String> =
            super::blobs::PARTS_NAMED.iter().zip(of).map(|(part, us)| format!("{part} {:.1} ms", ms(us))).collect();
        parts.join(", ")
    };
    let kinds: Vec<String> = KINDS_NAMED
        .iter()
        .zip(&HERE_KINDS)
        .map(|(kind, [loaded, compiled])| {
            format!(
                "{kind}: compiled {} in {:.1} ms, loaded with a blob {} in {:.1} ms",
                compiled[0].load(Ordering::Relaxed),
                ms(&compiled[1]),
                loaded[0].load(Ordering::Relaxed),
                ms(&loaded[1]),
            )
        })
        .collect();
    let [with_blob, without, queued] = super::blobs::totals();
    tracing::info!(
        "pipelines made by the title's threads in play, where a draw or dispatch stood for the making, this run:\n  \
         {};\n  {};\n  {}\n  of their {:.1} ms: those loaded with a blob {}; those compiled {}; the rest {:.1} ms\n  \
         by why each was not there for its ask:\n    {}\n    of the first kind, {} are variants of a pipeline kept \
         from the start for the draws of earlier runs; first asks for a quad mask variant not waited for \
         (LARP_PIPELINE_QUAD_WAIT=0) {}\n  since the start, on every thread: created \
         with a blob {}, without one {}, blobs the host refused by result code {}; blobs in the writer's queue now {}",
        by_how[..2].join("; "),
        by_how[2..4].join("; "),
        by_how[4..].join("; "),
        all,
        parts(&HERE_PARTS[0]),
        parts(&HERE_PARTS[1]),
        (all - timed).max(0.0),
        kinds.join(";\n    "),
        QUAD_NEW_OF_KEPT.load(Ordering::Relaxed),
        QUAD_NOT_WAITED.load(Ordering::Relaxed),
        with_blob,
        without,
        super::blobs::refused_by_code(),
        queued,
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BudgetedWait {
    SkipQuadVariant,
    Wait(Duration),
    DefaultPath,
}

fn budgeted_wait(
    lasting: bool,
    is_quad_variant: bool,
    dropped_once: bool,
    budget: Option<Duration>,
) -> BudgetedWait {
    match budget {
        Some(_) if !lasting && is_quad_variant => BudgetedWait::SkipQuadVariant,
        Some(d) if !lasting && !dropped_once => BudgetedWait::Wait(d),
        _ => BudgetedWait::DefaultPath,
    }
}

fn parse_wait_budget(raw: Option<&str>) -> Option<Duration> {
    let ms = raw?.trim().parse::<u64>().ok()?;
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// Opt-in per-frame wait budget (`LARP_PIPELINE_WAIT_MS=<ms>`) for
/// non-lasting graphics pipelines. Unset or 0 keeps the default wait path.
fn pipeline_wait_budget() -> Option<Duration> {
    static BUDGET: OnceLock<Option<Duration>> = OnceLock::new();
    *BUDGET.get_or_init(|| {
        let budget = parse_wait_budget(std::env::var("LARP_PIPELINE_WAIT_MS").ok().as_deref());
        if let Some(d) = budget {
            tracing::info!(
                budget_ms = d.as_millis() as u64,
                "pipelines: graphics pipelines use opt-in per-frame wait budget (LARP_PIPELINE_WAIT_MS)"
            );
        }
        budget
    })
}

/// Whether a draw or dispatch whose pipeline is being made waits for it,
/// however long that takes: nothing is dropped for a pipeline that is
/// being made. On where the title's watchdog can be fed
/// ([`feed_watchdog_at`]: this build of the title); otherwise the frame's
/// budget ([`wait`]) and the waits past it ([`wait_lasting`]).
///
/// Two cold runs dropped the first frames of work the title
/// sets up once and then carries from frame to frame (hair strands, the
/// sky's and the lights' caches), and stayed wrong minutes after every
/// pipeline was made (hair broken, the scene darker); a warm run,
/// same build, dropped almost nothing and was right. A warm run's late
/// pipeline is rare (18 first drops in all of it) and costs one load or
/// compile (a tenth of a second mostly; graphics ones are made on the
/// waiting thread), so it is waited for too.
fn waits_for_all() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = HEARTBEAT.load(Ordering::Relaxed) != 0;
        tracing::info!(
            on,
            "pipelines: draws and dispatches wait for every pipeline being made, however long (where the title's \
             watchdog is fed)"
        );
        on
    })
}

/// The title's watchdog heartbeat (0: not known for this build).
static HEARTBEAT: AtomicUsize = AtomicUsize::new(0);

/// The title's watchdog heartbeat is at `at` (`larp_loader::watchdog_heartbeat`).
pub(crate) fn feed_watchdog_at(at: usize) {
    HEARTBEAT.store(at, Ordering::Relaxed);
    feeder();
}

/// Whether the watchdog is fed for the whole run and not only while a title
/// thread waits for a pipeline: with GPU-based validation on
/// (`LARP_D3D12_GBV` with the debug layer; `crate::host`). Validation
/// patches every shader, a pipeline's first use then takes a third of a
/// second to a second with no title thread in [`wait_for`], and the
/// world's first frame outlasts the watchdog's 30 seconds (one run
/// was ended by the watchdog). A frame's time under validation
/// says nothing the watchdog should judge.
fn feeds_always() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var_os("LARP_D3D12_DEBUG").is_some()
            && std::env::var_os("LARP_D3D12_GBV").is_some()
    })
}

/// Title threads waiting in [`wait_for`] now.
static IN_WAIT: AtomicU64 = AtomicU64::new(0);

/// A stretch of time in which title threads waited for pipelines
/// ([`wait_for`]), from the first wait to the last one's end with less
/// than a second between waits.
struct Episode {
    began: Instant,
    frame: u64,
    /// Library loads and compiles so far when it began, and those made by
    /// title threads ([`MADE_HERE`]).
    made: u64,
    here: u64,
    waits: u64,
    longest: Duration,
    /// When the last wait ended (`None` while one is under way).
    ended: Option<Instant>,
    /// When it was last said while under way ([`tell_episode`]).
    told: Option<Instant>,
}

static EPISODE: Mutex<Option<Episode>> = Mutex::new(None);

/// Library loads and compiles so far.
fn made_so_far() -> u64 {
    super::blobs::MADE.load(Ordering::Relaxed) + super::blobs::LOADED.load(Ordering::Relaxed)
}

/// Episodes under a second, and their milliseconds (said in the
/// "host pipelines: all made" line).
static SHORT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Waits for `p` until it is made: on this thread if no worker has taken
/// it, else until the worker is done. The watchdog is fed meanwhile
/// ([`feeder`]).
///
/// A compute pipeline is made here too, not put at the front of the queue
/// for a worker: in one cold run a thread that waited hid the title's next
/// dispatch, so one pipeline was made at a time (240 compute
/// pipelines, one or two in flight, 7 of the 8 workers idle). With every
/// pipeline queued at creation ([`created`]) the workers are all busy, and
/// a pipeline put at the front waited for one of them to come free; made
/// here, the title's next need is a compiler of its own beside the
/// workers. (The budgeted waits leave compute to the workers: a compile
/// can take many seconds, and those waits can end.)
fn wait_for(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait until made");
    feeder();
    if IN_WAIT.fetch_add(1, Ordering::Relaxed) == 0 {
        let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
        match episode.as_mut() {
            Some(e) => e.ended = None,
            None => {
                *episode = Some(Episode {
                    began: Instant::now(),
                    frame,
                    made: made_so_far(),
                    here: MADE_HERE.load(Ordering::Relaxed),
                    waits: 0,
                    longest: Duration::ZERO,
                    ended: None,
                    told: None,
                })
            }
        }
    }
    let started = Instant::now();
    let here = claim(p);
    if here {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineMake, frame);
        make_here(p);
    } else {
        let _noted = crate::stall::doing(crate::stall::Doing::PipelineWait, frame);
        let (lock, done) = &DONE;
        let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
        let mut said = Duration::from_secs(60);
        while p.made.get().is_none() {
            held = done.wait_timeout(held, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
            if started.elapsed() >= said {
                said *= 2;
                tracing::warn!(
                    s = started.elapsed().as_secs(),
                    being_made = waiting(),
                    shaders = ?p.shaders,
                    "pipeline: a draw or dispatch is still waiting for it"
                );
            }
        }
    }
    let waited = started.elapsed();
    if long_in_play(waited, holding_input()) {
        // Said for the first 16 and then at each power of two: which pipeline
        // a frame of the world stood for, and whether this thread made it.
        static SAID: AtomicU64 = AtomicU64::new(0);
        let nth = SAID.fetch_add(1, Ordering::Relaxed) + 1;
        if nth <= 16 || nth.is_power_of_two() {
            tracing::info!(
                ms = waited.as_millis() as u64,
                made_by_this_thread = here,
                compute = p.computes(),
                lasting = p.lasting(),
                quad_mask_variant = p.base.is_some(),
                listed = p.listed.load(Ordering::Relaxed),
                shaders = ?p.shaders,
                nth,
                "pipeline: a draw or dispatch waited for its pipeline in play"
            );
        }
    }
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = episode.as_mut() {
        e.waits += 1;
        e.longest = e.longest.max(waited);
        if IN_WAIT.fetch_sub(1, Ordering::Relaxed) == 1 {
            e.ended = Some(Instant::now());
        }
    } else {
        IN_WAIT.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A wait for a pipeline long enough to be seen as a hitch.
const LONG_WAIT: Duration = Duration::from_millis(250);

/// Whether a wait of `waited` is said in the log ([`wait_for`]): a long one
/// once the title has its input (while it is held at its menu every draw
/// waits for the pipelines being made, and the count across the top says so).
fn long_in_play(waited: Duration, holding: bool) -> bool {
    !holding && waited >= LONG_WAIT
}

/// Ends the episode if no wait is under way and the last ended a second
/// ago or more: said in a line if it took a second or more.
fn end_episode() {
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_ref() else { return };
    let Some(ended) = e.ended else { return };
    if IN_WAIT.load(Ordering::Relaxed) != 0 || ended.elapsed() < Duration::from_secs(1) {
        return;
    }
    let took = ended.duration_since(e.began);
    if took >= Duration::from_secs(1) {
        tracing::debug!(
            frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
            first_frame = e.frame,
            s = format_args!("{:.1}", took.as_secs_f64()),
            pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
            waits = e.waits,
            longest_s = format_args!("{:.1}", e.longest.as_secs_f64()),
            still_being_made = waiting(),
            "pipelines: title threads waited for pipelines being made"
        );
    } else {
        SHORT[0].fetch_add(1, Ordering::Relaxed);
        SHORT[1].fetch_add(took.as_millis() as u64, Ordering::Relaxed);
    }
    *episode = None;
}

/// Says an episode under way every 30 s (its end is said by
/// [`end_episode`]; in one run it never ended, and no single wait reached
/// the minute that [`wait_for`] warns at): how long so far, the pipelines
/// made meanwhile (by anyone: loaded or compiled), and who is making what.
fn tell_episode() {
    const EVERY: Duration = Duration::from_secs(30);
    let mut episode = EPISODE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(e) = episode.as_mut() else { return };
    if e.told.unwrap_or(e.began).elapsed() < EVERY {
        return;
    }
    e.told = Some(Instant::now());
    let workers = WORKERS.load(Ordering::Relaxed);
    let busy = BUSY.load(Ordering::Relaxed);
    tracing::debug!(
        s = e.began.elapsed().as_secs(),
        first_frame = e.frame,
        frames_begun_meanwhile = crate::frame::current().saturating_sub(e.frame),
        pipelines_made_meanwhile = made_so_far().saturating_sub(e.made),
        made_by_title_threads = MADE_HERE.load(Ordering::Relaxed).saturating_sub(e.here),
        waits_ended = e.waits,
        title_threads_waiting = IN_WAIT.load(Ordering::Relaxed),
        title_threads_making = HERE_NOW.load(Ordering::Relaxed),
        workers_making = busy,
        workers_idle = workers.saturating_sub(busy),
        being_made = waiting(),
        "pipelines: title threads are waiting for pipelines being made (every 30 s while it lasts)"
    );
}

/// Starts, once, the thread that feeds the title's watchdog twice a second
/// while pipelines are queued or being made ([`WAITING`]) or a title thread
/// waits for one, or all the time ([`feeds_always`]) (its heartbeat changes,
/// as when the title advances: the watchdog ends the title after 30 seconds
/// without a change), and ends the wait episodes ([`end_episode`]).
///
/// While the queue is not empty, and not only while a title thread waits
/// in here: at its start the title maps its memory pool for some hundred
/// frames' worth of time without ending a frame, in no call of ours, and
/// that stretch grows with what the workers compile beside it (2.3 s with
/// every pipeline loaded from its blob in one run; with the blobs refused
/// and compiled anew, 88 s in another, and three more were ended by
/// the watchdog 30 s into it with no wait of ours under way).
fn feeder() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new().name("larp-watchdog-feed".into()).spawn(|| {
            let mut fed = false;
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let at = HEARTBEAT.load(Ordering::Relaxed);
                if at != 0
                    && (WAITING.load(Ordering::Relaxed) != 0
                        || IN_WAIT.load(Ordering::Relaxed) != 0
                        || AT_PHASES.load(Ordering::Relaxed)
                        || feeds_always())
                {
                    // SAFETY: the heartbeat of this build of the title
                    // (`larp_loader::watchdog_heartbeat`), an aligned
                    // 8-byte value in its mapped data; the title only
                    // stores times there and compares them.
                    unsafe { (*(at as *const AtomicU64)).fetch_add(1, Ordering::Relaxed) };
                    FEEDS.fetch_add(1, Ordering::Relaxed);
                    if !fed {
                        fed = true;
                        if feeds_always() {
                            tracing::info!("title's watchdog: fed for the whole run (GPU-based validation is on)");
                        } else {
                            tracing::info!("title's watchdog: fed while pipelines are being made");
                        }
                    }
                }
                end_episode();
                tell_episode();
            }
        });
        if let Err(e) = spawned {
            tracing::warn!(error = %e, "title's watchdog: no thread to feed it");
        }
    });
}

/// Times the watchdog was fed ([`feeder`]).
static FEEDS: AtomicU64 = AtomicU64::new(0);

/// The waits past the frame's budget ([`wait_lasting`]) go only to work
/// the title asks for once (as first made they did not):
///
/// - Only in the frame a pipeline is first asked for. A program the title
///   runs every frame asks again in the next one and loses one frame's
///   output; one it runs once has no next frame. At world entry in one cold run
///   753 pipelines' lasting work and 562 others
///   were dropped in one frame; "made after drops" showed most of them
///   running every frame (CS_ComputeImposterTransform: 16,294 dispatches
///   dropped over 54 frames), and 15 of the 17 waits were lost, at
///   4 s a frame, until the 60 s the run had were gone.
/// - The pipeline waited for goes to the front of the queue: it waited
///   behind the 1,145 asked for before it, which a 4 s wait cannot outlast.
/// - In place of 60 s per run: waits bank a quarter of the time that
///   passes, up to this, so later once-work (a character baked as it
///   streams in) still finds some, and frames are held for no more than a
///   quarter of any long stretch.
const LASTING_BANK: Duration = Duration::from_secs(8);

/// Puts `p`, asked for and not taken by a worker yet, at the front of the queue.
fn bump(p: &Arc<Pending>) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if p.queue_state.load(Ordering::Relaxed) == REQUESTED {
        // The entry further back is passed over once a worker has taken it.
        queue.requested.push_front(p.clone());
    }
}

/// A draw or dispatch keeps what it would write when its pipeline is still
/// being made:
///
/// - A graphics pipeline no worker has taken yet is made by the title's
///   thread that waits for it, within the frame's wait ([`wait`]), not
///   behind the queued ones. In one run the workers were
///   at the compute programs a change had made new (1,757 queued), and the
///   decoration bake's first draw (`PS_BakeDecorations`) waited
///   its 500 ms for one of them to come free and was dropped: its pipeline
///   was made 0.8 s after its first bind, the driver's part in 11 ms.
///   Graphics pipelines took a driver at most 2.1 s in those runs
///   (90% under 0.45 s); compute pipelines up to 14 s (90% under 2.6 s),
///   and are left to the workers.
/// - A draw or dispatch whose loss lasts ([`Pending::lasting`]) waits on
///   past the frame's wait ([`wait_lasting`]).
///
/// Takes `p` from the queue for the calling thread to make, if it is queued
/// and no worker has taken it ([`Queue::pop`] passes it over then); whether
/// it did.
fn claim(p: &Pending) -> bool {
    let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let state = p.queue_state.load(Ordering::Relaxed);
    if state != QUEUED && state != REQUESTED {
        return false;
    }
    p.queue_state.store(MAKING, Ordering::Relaxed);
    true
}

/// Makes `p` on this thread ([`claim`]ed): counted as a worker counts it,
/// and the last one made says the queue ran out as a worker would (in one run
/// title threads made the last ones of world entry, and the "all
/// made" line after it never came).
fn make_here(p: &Arc<Pending>) {
    HERE_NOW.fetch_add(1, Ordering::Relaxed);
    let _ = super::blobs::take_parts();
    let kind = p.kind_now();
    let began = Instant::now();
    p.make(false);
    let took = began.elapsed().as_micros() as u64;
    let parts = super::blobs::take_parts();
    if !holding_input() {
        let how = &HERE_IN_PLAY[parts.how.min(super::blobs::HOWS.len() - 1)];
        how[0].fetch_add(1, Ordering::Relaxed);
        how[1].fetch_add(took, Ordering::Relaxed);
        how[2].fetch_max(took, Ordering::Relaxed);
        let compiled = usize::from(parts.how >= super::blobs::HOW_COMPILED_FROM);
        for (sum, us) in HERE_PARTS[compiled].iter().zip(parts.us) {
            sum.fetch_add(us, Ordering::Relaxed);
        }
        if parts.how != 0 {
            let of_kind = &HERE_KINDS[kind][compiled];
            of_kind[0].fetch_add(1, Ordering::Relaxed);
            of_kind[1].fetch_add(took, Ordering::Relaxed);
            if kind == KIND_QUAD_NEW && p.base.as_ref().is_some_and(|base| base.wanted.load(Ordering::Relaxed)) {
                QUAD_NEW_OF_KEPT.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    HERE_NOW.fetch_sub(1, Ordering::Relaxed);
    MADE_HERE.fetch_add(1, Ordering::Relaxed);
    finished();
}

/// Pipelines made by the title's threads that waited for them ([`claim`]).
static MADE_HERE: AtomicU64 = AtomicU64::new(0);
/// Of those, the ones made once the title had its input, by what the blobs
/// had for them (`super::blobs::HOWS`): how many, their microseconds and
/// the longest; and the microseconds of their timed parts
/// (`super::blobs::PARTS_NAMED`).
static HERE_IN_PLAY: [[AtomicU64; 3]; super::blobs::HOWS.len()] =
    [const { [const { AtomicU64::new(0) }; 3] }; super::blobs::HOWS.len()];
/// (The parts of those loaded with a blob, and of those compiled.)
static HERE_PARTS: [[AtomicU64; super::blobs::PARTS_NAMED.len()]; 2] =
    [const { [const { AtomicU64::new(0) }; super::blobs::PARTS_NAMED.len()] }; 2];
/// And by why the start had not left each as its first ask needs it
/// ([`Pending::kind_now`], [`KINDS_NAMED`]): of those loaded with a blob
/// and of those compiled, how many and their microseconds.
static HERE_KINDS: [[[AtomicU64; 2]; 2]; KINDS_NAMED.len()] =
    [const { [const { [const { AtomicU64::new(0) }; 2] }; 2] }; KINDS_NAMED.len()];
/// Of the quad mask variants first asked for in this run that a title
/// thread made in play, those of a pipeline kept from the start for the
/// draws of earlier runs ([`want`]): what making the variants of the kept
/// ones at the start would have had made.
static QUAD_NEW_OF_KEPT: AtomicU64 = AtomicU64::new(0);

/// Why a pipeline a title thread makes in play was not there for its ask
/// ([`Pending::kind_now`]).
const KINDS_NAMED: [&str; 6] = [
    "quad mask variants no run had asked for before (known only at their draw; listed now for the next start)",
    "quad mask variants the list had",
    "pipelines the title created in this run that the list of earlier runs' creations lacked",
    "listed pipelines no worker had reached",
    "pipelines made at the start and released, their blob for the first draw",
    "quad mask variants made ahead at the start and not kept, their blob for the first draw",
];
const KIND_QUAD_NEW: usize = 0;
const KIND_QUAD_LISTED: usize = 1;
const KIND_CREATED_NOW: usize = 2;
const KIND_LISTED_NOT_REACHED: usize = 3;
const KIND_RELEASED: usize = 4;
const KIND_QUAD_AHEAD: usize = 5;
/// Title threads making a pipeline now ([`make_here`]), workers making one
/// now, and workers started ([`workers`]).
static HERE_NOW: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicU64 = AtomicU64::new(0);
static WORKERS: AtomicU64 = AtomicU64::new(0);

/// Pipelines being made now, by workers and by title threads.
pub(crate) fn making_now() -> u64 {
    BUSY.load(Ordering::Relaxed) + HERE_NOW.load(Ordering::Relaxed)
}

/// What all of a frame's waits past its budget may take ([`wait_lasting`]).
const LASTING_FRAME: Duration = Duration::from_secs(4);

/// Waits on for `p` after the frame's budget ([`wait`]) when what its draw
/// or dispatch writes would be lost for good: up to [`LASTING_FRAME`] for
/// all of a frame's such waits together, and what is banked
/// ([`LASTING_BANK`]), so no frame is held anywhere near the title's watchdog (about 30 s
/// without its main thread advancing, `larp-loader` `hooks`). A compute
/// pipeline is waited for, not made here: one can take a driver many
/// seconds, and a wait can end.
fn wait_lasting(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait past the frame's budget");
    /// The frame `frame_spent` is of; what was taken of it; what is
    /// banked ([`LASTING_BANK`]) and when that was last counted.
    struct Spent {
        frame: u64,
        frame_spent: Duration,
        bank: Option<(Duration, Instant)>,
    }
    static SPENT: Mutex<Spent> = Mutex::new(Spent {
        frame: u64::MAX,
        frame_spent: Duration::ZERO,
        bank: None,
    });
    let left = {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame != frame {
            (spent.frame, spent.frame_spent) = (frame, Duration::ZERO);
        }
        let now = Instant::now();
        let (banked, at) = spent.bank.unwrap_or((LASTING_BANK, now));
        let room = (banked + now.duration_since(at) / 4).min(LASTING_BANK);
        spent.bank = Some((room, now));
        let left = LASTING_FRAME.saturating_sub(spent.frame_spent).min(room);
        spent.frame_spent += left;
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = banked.saturating_sub(left);
        }
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    if !p.computes() && claim(p) {
        make_here(p);
    } else {
        bump(p);
        until_made(p, left);
    }
    let waited = started.elapsed().min(left);
    {
        let mut spent = SPENT.lock().unwrap_or_else(|e| e.into_inner());
        if spent.frame == frame {
            spent.frame_spent = spent.frame_spent.saturating_sub(left - waited);
        }
        if let Some((banked, _)) = spent.bank.as_mut() {
            *banked = (*banked + (left - waited)).min(LASTING_BANK);
        }
    }
    let kept = p.made.get().is_some();
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        tracing::debug!(
            frame,
            ms = waited.as_millis() as u64,
            kept,
            "pipeline: a draw or dispatch whose loss would last waited for it past the frame's budget (the first)"
        );
    });
    KEPT[usize::from(!kept)].fetch_add(1, Ordering::Relaxed);
    KEPT_MS.fetch_add(waited.as_millis() as u64, Ordering::Relaxed);
}

/// Waits past the frames' budgets ([`wait_lasting`]) that ended with the
/// pipeline made, and those that did not; and their milliseconds.
static KEPT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static KEPT_MS: AtomicU64 = AtomicU64::new(0);

/// Waits until `p` is made or `left` has passed.
fn until_made(p: &Pending, left: Duration) {
    let started = Instant::now();
    let (lock, done) = &DONE;
    let mut held = lock.lock().unwrap_or_else(|e| e.into_inner());
    while p.made.get().is_none() {
        let rest = left.saturating_sub(started.elapsed());
        if rest.is_zero() {
            break;
        }
        held = done.wait_timeout(held, rest).unwrap_or_else(|e| e.into_inner()).0;
    }
}

/// The key of the quad mask variant of the pipeline with `key`.
fn quad_key(key: &str) -> String {
    blake3::hash(format!("{key} quad mask").as_bytes()).to_hex()[..32].to_owned()
}

/// Title pipelines by key: the title's creation of one the list named
/// gets the one queued or made already, and so does a second creation of
/// the same.
static SHARED: Mutex<Option<HashMap<String, Arc<Pending>>>> = Mutex::new(None);

/// The one pipeline with `p`'s key.
pub(crate) fn shared(p: Pending) -> Arc<Pending> {
    let mut shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
    shared.get_or_insert_with(HashMap::new).entry(p.key.clone()).or_insert_with(|| Arc::new(p)).clone()
}

/// Hands `p` to the workers unless it is queued or made, or one of its
/// shaders is skipped (`LARP_SKIP_PIPELINES`).
fn queue(p: &Arc<Pending>) {
    // One made and released already has its blob: its first draw makes it.
    if p.warmed.load(Ordering::Relaxed) {
        return;
    }
    if super::skipped_shader(&p.shaders).is_none() && !p.shaders.is_empty() {
        start(p, QUEUED);
    }
}

/// At the title's creation of a pipeline: the one with its key, queued for
/// the workers. The first creation starts the listed ones ([`listed`]).
pub(crate) fn created(p: Pending) -> Arc<Pending> {
    static LISTED: std::sync::Once = std::sync::Once::new();
    LISTED.call_once(listed);
    CREATED[usize::from(p.computes())].fetch_add(1, Ordering::Relaxed);
    let p = shared(p);
    placed(&p, 1);
    queue(&p);
    if SEEDED.load(Ordering::Relaxed) {
        // What the lists say of one the list of creations lacks: every
        // one, in a first run with a seed list.
        let plan = PLAN.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(plan) = plan {
            at_start(&p, &plan);
        }
    }
    p
}

/// What a start's lists say of the title's pipelines, by key ([`listed`]).
struct Plan {
    /// Those made at the start and kept ([`want`]): the graphics pipelines
    /// the draws of earlier runs asked for, variants among them by their
    /// own keys, as many as fit.
    wanted: HashSet<String>,
    /// Of them, those only the seed list names: kept on a guess
    /// ([`Pending::guessed`]).
    seeded: HashSet<String>,
    /// The pipelines a draw asked a quad mask variant of: made with them.
    with_variant: HashSet<String>,
    /// Whether the variants of the other kept ones are made too
    /// ([`variants_ahead`]), and the pipelines whose are kept alive.
    variants: bool,
    kept_variants: HashSet<String>,
}

/// The start's plan, for the creations that come once it is made, where a
/// seed list was read ([`SEEDED`]): a run of an install with no list of
/// creations yet has every pipeline from the title's own creation of it.
static PLAN: Mutex<Option<Arc<Plan>>> = Mutex::new(None);
static SEEDED: AtomicBool = AtomicBool::new(false);

/// Does for the title pipeline `p`, listed or just created, what the
/// start's lists say, once: it is queued; kept if a draw of an earlier run
/// asked for it; its quad mask variant ([`Pending::quad_of`]) is queued
/// with it if a draw asked for that; and if none did and `p` is kept, the
/// variant is queued all the same ([`variants_ahead`]), to be kept or made
/// for its blob alone. How many it kept, the listed variants and the
/// variants made ahead it queued.
fn at_start(p: &Arc<Pending>, plan: &Plan) -> [u64; 3] {
    if p.base.is_some() || p.planned.swap(true, Ordering::Relaxed) {
        return [0; 3];
    }
    let keep = |q: &Arc<Pending>, guessed: bool| {
        if guessed {
            q.guessed.store(true, Ordering::Relaxed);
        }
        want(q);
    };
    let [mut kept, mut variants, mut ahead] = [0u64; 3];
    let wanted = plan.wanted.contains(p.key());
    if wanted {
        keep(p, plan.seeded.contains(p.key()));
        kept += 1;
    }
    queue(p);
    if p.graphics.is_none() {
        return [kept, 0, 0];
    }
    if plan.with_variant.contains(p.key()) {
        let variant = shared(Pending::quad_of(p));
        variant.listed.store(true, Ordering::Relaxed);
        if plan.wanted.contains(variant.key()) {
            keep(&variant, plan.seeded.contains(variant.key()));
            kept += 1;
        }
        queue(&variant);
        variants += 1;
    } else if wanted && plan.variants {
        let variant = shared(Pending::quad_of(p));
        variant.ahead_variant.store(true, Ordering::Relaxed);
        if plan.kept_variants.contains(p.key()) {
            keep(&variant, true);
        }
        VARIANTS[V_QUEUED].fetch_add(1, Ordering::Relaxed);
        queue(&variant);
        ahead += 1;
    }
    [kept, variants, ahead]
}

/// Queues every pipeline the list of earlier runs names
/// (`super::created`), on a thread of its own, and starts the progress
/// ([`progress`]). The title creates its first pipelines in its first
/// seconds, before its menu; from then the workers have the whole set, the
/// second batch included, which the title itself creates only when its
/// world loads.
///
/// Prewarm quad mask variants ([`Pending::quad_of`]) only for pipeline
/// keys a previous draw requested. Many pipelines share render targets
/// with fading draws but never use the mask. A first request for a new
/// variant is handled by [`ready`], including its usual cache lookup.
fn listed() {
    HOLD.store(true, Ordering::Relaxed);
    let spawned = std::thread::Builder::new().name("larp-pipelines-listed".into()).spawn(|| {
        let began = Instant::now();
        let bytes = super::created::container_bytes();
        let mut stored = super::created::ListedShaders::new(&bytes);
        let mut with_variant = super::created::quads();
        // Those the draws of earlier runs asked for, the last run's first,
        // as many as fit ([`keep_budget`]).
        let drawn = if keep_budget() == 0 { Vec::new() } else { super::created::drawn() };
        // (Those made ahead in play have what the list leaves, and an
        // eighth at the least: [`ahead_room`].)
        let for_list = if ahead_on() { keep_budget() - keep_budget() / 8 } else { keep_budget() };
        let (mut wanted, wanted_bytes) = super::created::drawn_within(&drawn, for_list);
        // Behind this install's own lists, those of the seed list
        // (`super::created::seed`): what it names that the own lists lack,
        // within what they leave. Not read where nothing is kept.
        let (seed, seed_from) = match if keep_budget() == 0 { None } else { super::created::seed() } {
            Some((seed, from)) => (Some(seed), from),
            None => (None, ""),
        };
        let (seed_drawn, seed_quads) = super::created::seed_behind(seed.as_ref(), &drawn, &with_variant);
        let (seeded, seeded_bytes) = super::created::drawn_within(&seed_drawn, for_list - wanted_bytes);
        with_variant.extend(seed_quads.iter().cloned());
        // The quad mask variants no list has, of the pipelines kept
        // ([`variants_ahead`]): kept alive in the order of the lists while
        // they fit in what is left, each counted as its pipeline's blob (its
        // own is not known before it is first made).
        let mode = variants_ahead();
        let variant_keys: HashSet<String> = with_variant.iter().map(|key| quad_key(key)).collect();
        let kept_in_order = drawn
            .iter()
            .filter(|(key, _)| wanted.contains(key))
            .chain(seed_drawn.iter().filter(|(key, _)| seeded.contains(key)));
        let room = if mode == VARIANTS_KEPT { for_list - wanted_bytes - seeded_bytes } else { 0 };
        let (variants_most, kept_variants, variants_bytes) = if mode == VARIANTS_OFF {
            (0, HashSet::new(), 0)
        } else {
            super::created::variants_within(kept_in_order, &with_variant, &variant_keys, room)
        };
        {
            let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
            GUESS_ROOM.store(for_list - wanted_bytes, Ordering::Relaxed);
            GUESSED_BYTES.store(0, Ordering::Relaxed);
        }
        if ahead_on() {
            AHEAD_ROOM.store(keep_budget() - wanted_bytes - seeded_bytes - variants_bytes, Ordering::Relaxed);
        }
        let own_kept = wanted.len();
        wanted.extend(seeded.iter().cloned());
        let plan = Arc::new(Plan { wanted, seeded, with_variant, variants: mode != VARIANTS_OFF, kept_variants });
        // (Before the list is gone through: a creation of the title's
        // either sees the plan or is in [`SHARED`] by the time those are
        // gone through below.)
        *PLAN.lock().unwrap_or_else(|e| e.into_inner()) = Some(plan.clone());
        SEEDED.store(seed.is_some(), Ordering::Relaxed);
        let Plan { wanted, seeded, kept_variants, .. } = &*plan;
        let [mut queued, mut variants, mut without_shader, mut kept, mut ahead] = [0u64; 5];
        super::created::visit_list(|listed| {
            let shaders: Option<Vec<Arc<Shader>>> = listed
                .shaders
                .iter()
                .map(|(stage, hash)| stored.resolve(stage, hash))
                .collect();
            let Some(shaders) = shaders else {
                without_shader += 1;
                return;
            };
            let p = shared(Pending::new(shaders, listed.graphics()));
            p.listed.store(true, Ordering::Relaxed);
            placed(&p, 0);
            let did = at_start(&p, &plan);
            kept += did[0];
            queued += 1;
            variants += did[1];
            ahead += did[2];
        });
        if seed.is_some() {
            // The title's creations so far that the list of creations
            // lacks: in a first run with a seed list, all of them.
            let created: Vec<Arc<Pending>> = {
                let shared = SHARED.lock().unwrap_or_else(|e| e.into_inner());
                shared.as_ref().map_or_else(Vec::new, |all| all.values().cloned().collect())
            };
            for p in &created {
                let did = at_start(p, &plan);
                kept += did[0];
                variants += did[1];
                ahead += did[2];
            }
        }
        if let Some(seed) = &seed {
            tracing::info!(
                "pipelines: the seed list ({}) names {} graphics pipelines draws asked for and {} with a quad mask \
                 variant ({} of its lines passed over); {} and {} of them are not in this install's own lists, and {} of \
                 those are made now and kept as its own are ({} MB of blobs by the seed's sizes, within what the own \
                 list leaves of LARP_PIPELINE_KEEP_MB). One the title has not created yet is made and kept when it \
                 is. LARP_PIPELINE_SEED=0 reads none",
                seed_from,
                seed.drawn.len(),
                seed.quads.len(),
                seed.passed_over,
                seed_drawn.len(),
                seed_quads.len(),
                seeded.len(),
                seeded_bytes >> 20,
            );
        }
        if mode != VARIANTS_OFF {
            tracing::info!(
                "pipelines: of the {} kept for the draws of earlier runs, {} have no quad mask variant in the lists \
                 (the others are variants themselves, or have theirs listed): those variants are made now too, {} \
                 queued (the rest are of pipelines the title has not created yet), {} of them to be kept ({} MB by \
                 their pipelines' blobs; the list leaves {} MB) and the rest for their blobs alone \
                 (LARP_PIPELINE_VARIANTS_AHEAD{}; `blob` keeps none, 0 makes none)",
                wanted.len(),
                variants_most,
                ahead,
                kept_variants.len(),
                variants_bytes >> 20,
                (for_list - wanted_bytes - seeded_bytes) >> 20,
                if mode == VARIANTS_BLOB { "=blob" } else { "" },
            );
        }
        if keep_budget() != 0 {
            let drawn_bytes: u64 = drawn.iter().map(|(_, bytes)| super::created::counted(*bytes)).sum();
            tracing::info!(
                "pipelines: of {} graphics pipelines the draws of earlier runs asked for, {} are made now and kept \
                 for this run's ({} MB of blobs within the list's {} MB of LARP_PIPELINE_KEEP_MB {}; {} of them \
                 among the listed creations); the other {} did not fit, {} MB of blobs",
                drawn.len(),
                own_kept,
                wanted_bytes >> 20,
                for_list >> 20,
                keep_budget() >> 20,
                kept,
                drawn.len() - own_kept,
                drawn_bytes.saturating_sub(wanted_bytes) >> 20,
            );
        }
        tracing::info!(
            listed = queued + without_shader,
            queued,
            quad_mask_variants = variants,
            quad_mask_variants_made_ahead = ahead,
            without_a_stored_shader = without_shader,
            ms = began.elapsed().as_millis() as u64,
            "pipelines: those of the title's creations in earlier runs are queued"
        );
        LISTED_QUEUED.store(true, Ordering::Relaxed);
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pipelines: no thread to queue the listed ones");
        LISTED_QUEUED.store(true, Ordering::Relaxed);
    }
    progress();
}

/// Whether [`listed`] has queued all it had.
static LISTED_QUEUED: AtomicBool = AtomicBool::new(false);

/// Whether the title is kept at its menu ([`holding_input`]).
static HOLD: AtomicBool = AtomicBool::new(false);

/// Whether the title gets no input yet: from its first creation of a
/// pipeline until the workers' queue has been empty for [`HOLD_EMPTY`]
/// with the listed pipelines queued. The title's menu shows and its world
/// does not start; the menu's own first batch is created within 4 s of
/// the first creation (58,003 graphics pipelines), far
/// faster than the workers make it, so a queue that long empty has no
/// more coming before a button is pressed. Held once: the pipelines the title creates
/// later (the second batch of a first run, with no list; tens in play)
/// are made beside the title.
pub fn holding_input() -> bool {
    HOLD.load(Ordering::Relaxed)
}

const HOLD_EMPTY: Duration = Duration::from_secs(3);

/// Whether the title stands in [`wait_until_all_made`] (its watchdog is
/// fed meanwhile, [`feeder`]).
static AT_PHASES: AtomicBool = AtomicBool::new(false);

/// Returns when no pipeline is queued or being made: called on the
/// title's thread where the title itself waits for all its pipeline jobs,
/// at the end of the routine that builds its render phases
/// (`frame_render_phases_create`).
/// That routine's constructors create the
/// title's second batch, some 23,500 pipelines, after the start is
/// pressed, and then wait with no limit for the console's compiles; here
/// a creation returns at once, so that wait is over at once and the world
/// started 23 s later with the batch still being made. In a run whose
/// list named the batch ([`listed`]) the queue is empty by then, and this
/// returns at once; in a first run the title stands on its loading screen
/// until the batch is made, the count at the top ([`progress`]).
pub fn wait_until_all_made() {
    let began = Instant::now();
    let waiting = WAITING.load(Ordering::Relaxed);
    feeder();
    AT_PHASES.store(true, Ordering::Relaxed);
    while WAITING.load(Ordering::Relaxed) > 0 {
        std::thread::sleep(Duration::from_millis(50));
    }
    AT_PHASES.store(false, Ordering::Relaxed);
    tracing::info!(
        queued_at_its_start = waiting,
        ms = began.elapsed().as_millis() as u64,
        "pipelines: the title's render phases are built, it was held until every queued pipeline was made"
    );
}

/// Pipelines made of those ever queued (by workers and by title threads).
static FINISHED: AtomicU64 = AtomicU64::new(0);

/// One left the queue made.
fn finished() {
    FINISHED.fetch_add(1, Ordering::Relaxed);
    if WAITING.fetch_sub(1, Ordering::Relaxed) == 1 {
        say_drained();
    }
}

/// Starts the thread that shows the queue's progress across the top of
/// the picture while pipelines are being made, a bar and "made / of" for
/// the batch since the queue was last empty (while the title is held, and
/// later for a batch of [`SHOWN_FROM`] or more), and that ends the hold.
fn progress() {
    /// A batch smaller than this after the hold is not shown: a handful
    /// made in play would flash the bar.
    const SHOWN_FROM: u64 = 10;
    let spawned = std::thread::Builder::new().name("larp-pipelines-progress".into()).spawn(|| {
        // What was finished when the batch began, and since when the queue is empty.
        let mut batch_from = FINISHED.load(Ordering::Relaxed);
        let mut batch_made_from = super::blobs::MADE.load(Ordering::Relaxed);
        let mut batch_loaded_from = super::blobs::LOADED.load(Ordering::Relaxed);
        let mut empty_since: Option<Instant> = None;
        let mut shown: Option<(u64, u64, bool)> = None;
        let mut last_commit_sample = Instant::now();
        let mut commit_warning_active = false;
        loop {
            std::thread::sleep(Duration::from_millis(250));
            if keep_graphics_pipelines() && last_commit_sample.elapsed() >= COMMIT_SAMPLE_INTERVAL {
                last_commit_sample = Instant::now();
                if let Some(commit) = SystemCommit::sample() {
                    let low = commit.headroom() < LOW_COMMIT_HEADROOM_BYTES;
                    if low && !commit_warning_active {
                        commit.report(LOW_COMMIT_HEADROOM_BYTES, "running");
                    }
                    commit_warning_active = low;
                }
            }
            let waiting = WAITING.load(Ordering::Relaxed);
            let made = FINISHED.load(Ordering::Relaxed).saturating_sub(batch_from);
            let of = made + waiting;
            let compiled = super::blobs::MADE.load(Ordering::Relaxed).saturating_sub(batch_made_from);
            let loaded = super::blobs::LOADED.load(Ordering::Relaxed).saturating_sub(batch_loaded_from);
            let loading_cache = loaded > 0 && loaded >= compiled;
            let hold = HOLD.load(Ordering::Relaxed);
            if waiting == 0 {
                let since = *empty_since.get_or_insert_with(Instant::now);
                if hold && LISTED_QUEUED.load(Ordering::Relaxed) && since.elapsed() >= HOLD_EMPTY {
                    HOLD.store(false, Ordering::Relaxed);
                    tracing::info!(
                        made,
                        resident_graphics = KEPT_FOR_DRAWS.load(Ordering::Relaxed),
                        loaded_with_blob = super::blobs::LOADED.load(Ordering::Relaxed),
                        skipped_with_blob = super::blobs::PASSED_OVER.load(Ordering::Relaxed),
                        created_without_blob = super::blobs::MADE.load(Ordering::Relaxed),
                        "pipelines: every queued one is made, the title gets its input"
                    );
                    if preload_asked(std::env::var("LARP_PRELOAD").ok().as_deref()) {
                        preload_done(made);
                    }
                }
                if !HOLD.load(Ordering::Relaxed) {
                    batch_from = FINISHED.load(Ordering::Relaxed);
                    batch_made_from = super::blobs::MADE.load(Ordering::Relaxed);
                    batch_loaded_from = super::blobs::LOADED.load(Ordering::Relaxed);
                    if shown.take().is_some() {
                        crate::overlay::hide_top();
                    }
                    continue;
                }
            } else {
                empty_since = None;
            }
            if (hold || of >= SHOWN_FROM) && shown != Some((made, of, loading_cache)) {
                shown = Some((made, of, loading_cache));
                crate::overlay::show_at_top(progress_panel(made, of, loading_cache));
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "pipelines: no thread for their progress, the title is not held at its menu");
        HOLD.store(false, Ordering::Relaxed);
    }
}

/// The progress panel: the count, and a bar under it, the panel widened
/// for a title longer than the English one ([`crate::overlay::Panel::fit`]).
fn progress_panel(made: u64, of: u64, loading_cache: bool) -> crate::overlay::Panel {
    use crate::overlay::{Band, Panel, Row, Span, Tone};
    const COLUMNS: u16 = 40;
    let key = if loading_cache { "overlay.loading_pipelines" } else { "overlay.compiling_pipelines" };
    let title = larp_core::i18n::text(key);
    let count = format!("{made} / {of}");
    let count_w = larp_core::i18n::display_width(&count) as u16;
    let filled = if of == 0 { u16::MAX } else { (made * u64::from(u16::MAX) / of) as u16 };
    Panel {
        columns: COLUMNS,
        rows: vec![
            Row {
                band: Band::Plain,
                spans: vec![
                    Span { column: 0, text: title.into(), tone: Tone::Text },
                    Span { column: COLUMNS.saturating_sub(count_w), text: count, tone: Tone::Value },
                ],
            },
            Row { band: Band::Meter { parts: vec![(filled, [120, 170, 255])], mark: None, thick: 4 }, spans: Vec::new() },
        ],
    }
    .fit(COLUMNS)
}

/// Title pipelines created (with shaders): graphics and mesh, compute.
static CREATED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Waits for `p` while frame `frame` has budget left ([`WAIT_BUDGET`]).
///
/// The frame's budget is one for all threads together: a thread that
/// waits takes what is left of it and gives back what it did not use.
/// Counted only when a wait had ended, the budget was one per thread: each
/// of the title's five recording threads began its first wait of a frame
/// with nothing counted yet and waited the whole half second, 2.5 s of
/// waiting in every frame in which pipelines were being made (several runs:
/// "2504 ms waiting for pipelines" in each such frame).
fn run_with_frame_budget(
    spent_lock: &Mutex<(u64, Duration)>,
    budget: Duration,
    frame: u64,
    f: impl FnOnce(Duration),
) {
    let left = {
        let mut spent = spent_lock.lock().unwrap_or_else(|e| e.into_inner());
        if spent.0 != frame {
            *spent = (frame, Duration::ZERO);
        }
        let left = budget.saturating_sub(spent.1);
        spent.1 += left;
        left
    };
    if left.is_zero() {
        return;
    }
    let started = Instant::now();
    f(left);
    let waited = started.elapsed().min(left);
    {
        let mut spent = spent_lock.lock().unwrap_or_else(|e| e.into_inner());
        // A frame that began meanwhile has its own budget.
        if spent.0 == frame {
            spent.1 = spent.1.saturating_sub(left - waited);
        }
    }
    #[cfg(feature = "diagnostics")]
    crate::copystat::add(
        crate::copystat::C::PipelineWaitUs,
        started.elapsed().as_micros() as u64,
    );
}

fn wait(p: &Arc<Pending>, frame: u64) {
    let _zone = larp_tracy::zone!("pipeline: wait in the frame's budget");
    // The frame the budget belongs to, and what was waited of it (or is
    // taken by a thread waiting now).
    static SPENT: Mutex<(u64, Duration)> = Mutex::new((u64::MAX, Duration::ZERO));
    run_with_frame_budget(&SPENT, WAIT_BUDGET, frame, |left| {
        // (A graphics pipeline takes a driver well under the budget mostly;
        // one made here can take longer, and the frame's budget is spent then.)
        if !p.computes() && claim(p) {
            make_here(p);
        } else {
            until_made(p, left);
        }
    });
}

/// Waits up to `budget` per title frame (shared across all threads) for a
/// worker to finish `p`, never calling `make_here()` on the title thread.
fn wait_budgeted(p: &Pending, frame: u64, budget: Duration) {
    let _zone = larp_tracy::zone!("pipeline: budgeted worker wait");
    static SPENT: Mutex<(u64, Duration)> = Mutex::new((u64::MAX, Duration::ZERO));
    run_with_frame_budget(&SPENT, budget, frame, |left| {
        until_made(p, left);
    });
}

/// Where a pipeline stands with the makers.
const NOT_QUEUED: u8 = 0;
/// Listed, or created by the title, and asked for by nothing yet.
const QUEUED: u8 = 1;
/// Released, and expected to be asked for soon ([`predict`]): ahead of the
/// queued, behind those asked for.
const AHEAD: u8 = 2;
/// A draw or dispatch asks for it now ([`ready`]): ahead of the queued.
const REQUESTED: u8 = 3;
const MAKING: u8 = 4;

struct Queue {
    /// Compute pipelines, made ahead of the graphics variants: the slowest
    /// to make start with every worker free, not as the last few. (Each
    /// lane in the order queued: largest shaders first took a quarter
    /// longer, 2,164 s against 1,731 s for the whole set made anew.)
    compute_queued: VecDeque<Arc<Pending>>,
    queued: VecDeque<Arc<Pending>>,
    requested: VecDeque<Arc<Pending>>,
    /// Those to make ahead ([`predict`]), not counted among the waiting
    /// ([`WAITING`]: nothing waits for them, and the title's watchdog and
    /// the progress across the picture are not theirs).
    ahead: VecDeque<Arc<Pending>>,
    /// Those made ahead and asked for by nothing yet, the oldest first,
    /// and the bytes they count as together ([`pool_in`]).
    pool: VecDeque<Arc<Pending>>,
    pool_bytes: u64,
}

impl Queue {
    const fn new() -> Self {
        Self {
            compute_queued: VecDeque::new(),
            queued: VecDeque::new(),
            requested: VecDeque::new(),
            ahead: VecDeque::new(),
            pool: VecDeque::new(),
            pool_bytes: 0,
        }
    }

    /// Queues a pipeline, or puts a queued one among those asked for.
    /// Returns whether it is new among the waiting ([`WAITING`]), or `None`
    /// if nothing changed.
    fn push(&mut self, p: &Arc<Pending>, priority: u8) -> Option<bool> {
        let prev = p.queue_state.load(Ordering::Relaxed);
        if prev >= priority {
            return None;
        }
        p.queue_state.store(priority, Ordering::Relaxed);
        if priority == REQUESTED {
            self.requested.push_back(p.clone());
        } else if p.computes() {
            self.compute_queued.push_back(p.clone());
        } else {
            self.queued.push_back(p.clone());
        }
        Some(prev == NOT_QUEUED || prev == AHEAD)
    }

    /// The next to make, and whether it is one made ahead, which is not
    /// among the waiting.
    fn pop(&mut self) -> Option<(Arc<Pending>, bool)> {
        // A requested entry can have been claimed by a title thread ([`claim`]).
        let requested = std::iter::from_fn(|| self.requested.pop_front())
            .find(|p| p.queue_state.load(Ordering::Relaxed) == REQUESTED);
        // One to make ahead can have been asked for since.
        let (requested, ahead) = match requested {
            Some(p) => (Some(p), false),
            None => {
                let p = std::iter::from_fn(|| self.ahead.pop_front())
                    .find(|p| p.queue_state.load(Ordering::Relaxed) == AHEAD);
                let ahead = p.is_some();
                (p, ahead)
            }
        };
        // A queued entry can have been asked for since, and claimed.
        let p = requested
            .or_else(|| {
                std::iter::from_fn(|| self.compute_queued.pop_front())
                    .find(|p| p.queue_state.load(Ordering::Relaxed) == QUEUED)
            })
            .or_else(|| {
                std::iter::from_fn(|| self.queued.pop_front())
                    .find(|p| p.queue_state.load(Ordering::Relaxed) == QUEUED)
            })?;
        p.queue_state.store(MAKING, Ordering::Relaxed);
        Some((p, ahead))
    }
}
static QUEUE: Mutex<Queue> = Mutex::new(Queue::new());
static AVAILABLE: Condvar = Condvar::new();

/// Queues `p`, or puts it ahead of the queued for a draw that asks. Queue
/// changes and worker claims happen under the same lock.
fn start(p: &Arc<Pending>, priority: u8) {
    // An ask looks under the lock ([`Queue::push`]): a worker may be about
    // to release the pipeline it is making ([`Pending::make`]).
    if priority != REQUESTED && p.queue_state.load(Ordering::Relaxed) >= priority {
        return;
    }
    if !workers() {
        if p.queue_state.swap(MAKING, Ordering::Relaxed) == NOT_QUEUED {
            p.make(false);
        }
        return;
    }
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if priority == REQUESTED && p.pooled.load(Ordering::Relaxed) {
        // A worker kept it aside between the ask and here ([`pool_in`]).
        adopt_in(&mut queue, p);
        return;
    }
    if let Some(new) = queue.push(p, priority) {
        if new {
            PEAK.fetch_max(WAITING.fetch_add(1, Ordering::Relaxed) + 1, Ordering::Relaxed);
        }
        AVAILABLE.notify_one();
    }
}

fn next() -> (Arc<Pending>, bool) {
    let mut queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(p) = queue.pop() {
            return p;
        }
        queue = AVAILABLE.wait(queue).unwrap_or_else(|e| e.into_inner());
    }
}

/// How many workers make pipelines: three quarters of the logical
/// processors, 2 to 24. A worker is busy for the whole of a compile (the
/// driver's compiler runs on the calling thread), and the whole set is
/// made while the title stands at its menu ([`holding_input`]), where it
/// has little to do itself. On a 32-thread PC (16 cores) the
/// driver's compiles run side by side, at a cost each: the 176 compute
/// pipelines over 0.2 s that one run made one or two at a time took 344 s
/// there, 427 s with eight in flight (1.24 times as long each)
/// and 710 s with 24 (an offline warm of that time on an empty cache, our
/// translation on the same threads, 2.06 times): 8 / 1.24 = 6.5 and
/// 24 / 2.06 = 11.7 compiles' worth at once. Offline, 32 threads made the
/// 83,579 listed pipelines anew in 253 s.
///
/// Fewer on a PC with less memory ([`default_workers_for`]), and more
/// while the title is held at its menu ([`hold_workers_for`]): the second
/// count, of which those past the first leave when the hold ends.
/// `LARP_PRELOAD_THREADS` (or `LARP_PRELOAD_CPU`) sets one count for both:
/// `low`, `medium`, `high`, `max` or a number.
fn worker_count() -> (usize, usize) {
    let logical = std::thread::available_parallelism().map_or(4, |n| n.get());
    let ram_gib = total_ram_gib();
    let default = default_workers_for(logical, ram_gib);
    let env_val = std::env::var("LARP_PRELOAD_THREADS")
        .or_else(|_| std::env::var("LARP_PRELOAD_CPU"))
        .ok();
    let asked = match env_val.as_deref().map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("low") => Some((logical / 4).max(1)),
        Some("medium" | "med") => Some((logical / 2).max(2)),
        Some("high") => Some((logical * 3 / 4).clamp(2, 24)),
        Some("max" | "full") => Some(logical.clamp(2, 32)),
        Some(n) => n.parse::<usize>().ok().map(|v| v.clamp(1, 32)),
        None => None,
    };
    let (workers, while_held) = match asked {
        Some(n) => (n, n),
        None => (default, hold_workers_for(logical, ram_gib)),
    };
    tracing::info!(workers, while_held, logical, ram_gib = ?ram_gib, "host pipeline workers: started");
    (workers, while_held)
}

/// Installed physical RAM in GiB (rounded down), or `None` if unavailable.
fn total_ram_gib() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut mem = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..unsafe { std::mem::zeroed() }
    };
    // SAFETY: `dwLength` is initialized to the struct's exact size.
    if unsafe { GlobalMemoryStatusEx(&mut mem) } != 0 && mem.ullTotalPhys > 0 {
        Some(mem.ullTotalPhys >> 30)
    } else {
        None
    }
}

/// Default pipeline compiler worker count: scaled to CPU threads AND capped by
/// physical RAM so concurrent D3D12 driver compiles (~400–600 MB working set each)
/// do not exhaust system memory or thrash the pagefile on 16–32 GiB PCs.
///
/// Measured on 12 threads with 32 GiB, the whole set made anew (83,961
/// pipelines, the driver's own cache empty): 8 workers 2,104 s and 9.9 GB
/// private at most, 9 workers 1,854 s and 9.5 GB, 12 workers 1,723 s and
/// 11.5 GB with 13 GB of the PC's memory still free.
fn default_workers_for(logical: usize, ram_gib: Option<u64>) -> usize {
    let cpu_target = (logical * 3 / 4).clamp(2, 24);
    cpu_target.min(memory_cap(ram_gib)).max(2)
}

/// The most workers a PC's memory lets compile at once.
fn memory_cap(ram_gib: Option<u64>) -> usize {
    // (A PC sold with n GiB reports a little under it: 31 for 32.)
    match ram_gib {
        Some(gb) if gb <= 16 => 4,
        Some(gb) if gb <= 24 => 6,
        Some(gb) if gb <= 32 => 12,
        Some(gb) if gb <= 64 => 16,
        Some(_) => 24,
        None => 8,
    }
}

/// How many workers make pipelines while the title is held at its menu
/// ([`holding_input`]): one for each logical processor, up to 24 and to what
/// the memory lets ([`memory_cap`]). The title draws its menu and nothing
/// else then, and the workers stay below its threads' priority.
fn hold_workers_for(logical: usize, ram_gib: Option<u64>) -> usize {
    logical.clamp(2, 24).min(memory_cap(ram_gib)).max(default_workers_for(logical, ram_gib))
}

/// Whether worker `index` leaves: one of those only the hold has
/// ([`hold_workers_for`]), once the hold is over.
fn leaves(index: usize, steady: usize, holding: bool) -> bool {
    index >= steady && !holding
}

/// The pipeline workers' stack size, if not the default (2 MiB).
///
/// The host driver compiles on these threads: under Wine, vkd3d-proton's
/// DXIL to SPIR-V translation recurses deep enough to pass 2 MiB on some of
/// the title's programs (taken from the Darner fork, `0a7cc751e`).
/// `LARP_WORKER_STACK_MB=<n>` sets it (`0`: the default); unset, 64 MiB
/// under Wine, the default elsewhere. Reserved, not committed: it costs
/// address space, not memory.
fn worker_stack() -> Option<usize> {
    let mb = std::env::var("LARP_WORKER_STACK_MB").ok().and_then(|v| v.trim().parse::<usize>().ok());
    match mb {
        Some(0) => None,
        Some(mb) => Some(mb.min(1024) << 20),
        None => crate::host::on_wine().then_some(64 << 20),
    }
}

/// Starts the workers ([`worker_count`]) on first use.
fn workers() -> bool {
    static RUNNING: OnceLock<bool> = OnceLock::new();
    *RUNNING.get_or_init(|| {
        let mut running = false;
        let (steady, while_held) = worker_count();
        for i in 0..while_held {
            let mut builder = std::thread::Builder::new().name(format!("larp-pipelines-{i}"));
            if let Some(stack) = worker_stack() {
                builder = builder.stack_size(stack);
            }
            let spawned = builder.spawn(move || {
                    let mut raised: Option<bool> = None;
                    loop {
                        if leaves(i, steady, holding_input()) {
                            WORKERS.fetch_sub(1, Ordering::Relaxed);
                            return;
                        }
                        let asked = Instant::now();
                        let (p, ahead) = next();
                        // Below the title's own threads (loading, recording),
                        // but not while it is held at its menu, where it has
                        // little to do ([`raise_in_hold`]).
                        let raise = raised_now(holding_input(), raise_in_hold());
                        if raised != Some(raise) {
                            raised = Some(raise);
                            // SAFETY: a plain call on our own thread.
                            unsafe {
                                use windows::Win32::System::Threading::*;
                                let priority =
                                    if raise { THREAD_PRIORITY_NORMAL } else { THREAD_PRIORITY_BELOW_NORMAL };
                                let _ = SetThreadPriority(GetCurrentThread(), priority);
                            }
                        }
                        let began = Instant::now();
                        BUSY.fetch_add(1, Ordering::Relaxed);
                        p.make(ahead);
                        BUSY.fetch_sub(1, Ordering::Relaxed);
                        let ns = |d: Duration| u64::try_from(d.as_nanos()).unwrap_or(u64::MAX);
                        WORKER_NS[0].fetch_add(ns(began - asked), Ordering::Relaxed);
                        WORKER_NS[1].fetch_add(ns(began.elapsed()), Ordering::Relaxed);
                        if !ahead {
                            finished();
                        }
                    }
                });
            if let Err(e) = spawned {
                tracing::warn!(error = %e, "host pipeline workers: one not started");
            } else {
                WORKERS.fetch_add(1, Ordering::Relaxed);
                running = true;
            }
        }
        running
    })
}

/// Whether the workers run at normal priority while the title is held at
/// its menu ([`holding_input`]), and below normal only from then on.
/// `LARP_PIPELINE_HOLD_PRIORITY=normal|below`.
fn raise_in_hold() -> bool {
    static RAISE: OnceLock<bool> = OnceLock::new();
    *RAISE.get_or_init(|| parse_raise_in_hold(std::env::var("LARP_PIPELINE_HOLD_PRIORITY").ok().as_deref()))
}

fn parse_raise_in_hold(value: Option<&str>) -> bool {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("normal" | "1") => true,
        Some("below" | "below_normal" | "0") => false,
        _ => RAISE_IN_HOLD_DEFAULT,
    }
}

const RAISE_IN_HOLD_DEFAULT: bool = false;

/// Whether a worker runs at normal priority for the pipeline it makes next.
fn raised_now(holding: bool, raise_in_hold: bool) -> bool {
    holding && raise_in_hold
}

/// The workers' time since the start, in ns: waiting for a pipeline to
/// make, and making them (of which the translations' and the host's are
/// `TRANSLATION_NS` and the blobs' counts). Read by [`say_drained`].
static WORKER_NS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// The most pipelines waiting at once since the workers last ran out.
static PEAK: AtomicU64 = AtomicU64::new(0);

/// The workers ran out of work: the "host pipelines: all made" line, after
/// a batch of 10 or more.
fn say_drained() {
    use super::blobs::{LOADED, MADE};
    if PEAK.swap(0, Ordering::Relaxed) >= 10 {
        tracing::debug!(
            made = MADE.load(Ordering::Relaxed),
            loaded = LOADED.load(Ordering::Relaxed),
            made_by_title_threads = MADE_HERE.load(Ordering::Relaxed),
            kept_for_draws = KEPT_FOR_DRAWS.load(Ordering::Relaxed),
            kept_for_earlier_runs_draws = KEPT_EARLIER[0].load(Ordering::Relaxed),
            kept_compute = KEPT_COMPUTE.load(Ordering::Relaxed),
            released_unasked = RELEASED.load(Ordering::Relaxed),
            not_made_blob_on_disk = super::blobs::PASSED_OVER.load(Ordering::Relaxed),
            lasting_waits_kept = KEPT[0].load(Ordering::Relaxed),
            lasting_waits_lost = KEPT[1].load(Ordering::Relaxed),
            lasting_wait_ms = KEPT_MS.load(Ordering::Relaxed),
            created_graphics = CREATED[0].load(Ordering::Relaxed),
            created_compute = CREATED[1].load(Ordering::Relaxed),
            short_wait_episodes = SHORT[0].load(Ordering::Relaxed),
            short_wait_episode_ms = SHORT[1].load(Ordering::Relaxed),
            watchdog_feeds = FEEDS.load(Ordering::Relaxed),
            resident_gb = format_args!("{:.1}", crate::host::private_resident() as f64 / 1e9),
            workers_waiting_s = WORKER_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            workers_making_s = WORKER_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            translating_s = super::TRANSLATION_NS[0].load(Ordering::Relaxed) / 1_000_000_000,
            waiting_for_translations_s =
                super::TRANSLATION_NS[1].load(Ordering::Relaxed) / 1_000_000_000,
            "host pipelines: all made"
        );
    }
}

/// Breakable-glass alpha prepass pixel shader that crashes AMD's `amdxc64`
/// shader compiler on RX 9060 XT / 9070 XT (RDNA 3/4). Skipped automatically
/// on AMD GPUs unless `LARP_AMD_GLASS_PREPASS=1`.
const AMD_GLASS_PREPASS: &str = "cad3ecfdcdcf2a7d";

/// Shader hashes whose pipelines are skipped via `LARP_LEAVE_OUT=<hash>[,...]`.
fn leave_out() -> &'static [String] {
    static HASHES: OnceLock<Vec<String>> = OnceLock::new();
    HASHES.get_or_init(|| {
        std::env::var("LARP_LEAVE_OUT")
            .unwrap_or_default()
            .split(',')
            .map(|h| h.trim().to_ascii_lowercase())
            .filter(|h| h.len() == 16 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .collect()
    })
}

fn amd_glass_left_out(shaders: &[Arc<Shader>]) -> bool {
    static ASKED: OnceLock<Option<bool>> = OnceLock::new();
    let asked = *ASKED.get_or_init(|| match std::env::var("LARP_AMD_GLASS_PREPASS").ok().as_deref() {
        Some("1") => Some(false),
        Some("0") => Some(true),
        _ => None,
    });
    let skip_on_amd = asked.unwrap_or_else(|| {
        static IS_WINDOWS_AMD: OnceLock<bool> = OnceLock::new();
        *IS_WINDOWS_AMD.get_or_init(|| !crate::host::on_wine() && crate::host::host().is_some_and(|h| h.is_amd()))
    });
    skip_on_amd && shaders.iter().any(|s| s.hash.eq_ignore_ascii_case(AMD_GLASS_PREPASS))
}

fn left_out(shaders: &[Arc<Shader>]) -> Option<&'static str> {
    if !leave_out().is_empty() && shaders.iter().any(|s| leave_out().contains(&s.hash)) {
        return Some("named in LARP_LEAVE_OUT");
    }
    if amd_glass_left_out(shaders) {
        return Some("AMD amdxc64 breakable-glass prepass crash workaround (LARP_AMD_GLASS_PREPASS=1 keeps it)");
    }
    None
}

/// `LARP_PRELOAD=1` (off unless set): the run only makes the pipelines the
/// list of earlier runs names, then leaves before any input, once the
/// list and the blobs are on disk; the next start finds them all and its
/// hold at the menu is short. `LARP_PRELOAD_FLUSH_S` (default 120): how long
/// it waits at most for the blob writer before leaving.
fn preload_done(made: u64) {
    super::blobs::save_created();
    // The blobs are written by their own thread: until it has none left.
    let limit = Duration::from_secs(flush_limit_s(std::env::var("LARP_PRELOAD_FLUSH_S").ok().as_deref()));
    let began = Instant::now();
    while !flushed(super::blobs::queued_writes(), began.elapsed(), limit) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let not_written = super::blobs::queued_writes();
    tracing::info!(made, blobs_not_written = not_written, "pipelines: preload done, leaving");
    std::process::exit(0);
}

const PRELOAD_FLUSH_S: u64 = 120;

/// Whether `LARP_PRELOAD`'s value asks for a preload run, which leaves
/// before any input: only `1` (or `on`, `true`, `yes`), case and
/// surrounding whitespace ignored. Anything else, empty and `0 ` (cmd
/// keeps the space in `set LARP_PRELOAD=0 && ...`) among them, is a
/// normal run.
fn preload_asked(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
}

/// `LARP_PRELOAD_FLUSH_S`'s value in seconds, [`PRELOAD_FLUSH_S`] when unset or not a number.
fn flush_limit_s(value: Option<&str>) -> u64 {
    value.and_then(|s| s.trim().parse().ok()).unwrap_or(PRELOAD_FLUSH_S)
}

/// Whether a preload run leaves: the blob writer has none queued (and had
/// a moment to be handed the last), or `limit` has passed. With a fixed
/// wait of 10 s a run of 12 workers left 5,722 of 74,632 blobs unwritten.
fn flushed(queued: u64, waited: Duration, limit: Duration) -> bool {
    waited >= limit || (queued == 0 && waited >= Duration::from_secs(1).min(limit))
}

#[cfg(test)]
#[path = "make/kept_tests.rs"]
mod kept_tests;

#[cfg(test)]
#[path = "make/ahead_tests.rs"]
mod ahead_tests;

#[cfg(test)]
#[path = "make/variants_tests.rs"]
mod variants_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keep_budget_is_megabytes_and_zero_keeps_none() {
        assert_eq!(parse_keep_budget(None), KEEP_MB << 20);
        assert_eq!(parse_keep_budget(Some("invalid")), KEEP_MB << 20);
        assert_eq!(parse_keep_budget(Some("0")), 0);
        assert_eq!(parse_keep_budget(Some(" 64 ")), 64 << 20);
        assert_eq!(parse_keep_budget(Some("18446744073709551615")), u64::MAX);
    }

    #[test]
    fn commit_headroom_saturates_at_zero() {
        let commit = SystemCommit { used: 60 << 30, limit: 64 << 30 };
        assert_eq!(commit.headroom(), 4 << 30);
        let over_limit = SystemCommit { used: 65 << 30, ..commit };
        assert_eq!(over_limit.headroom(), 0);
    }

    #[test]
    fn only_disk_warmed_unasked_pipelines_become_eligible_for_recreation() {
        let base = Arc::new(Pending::new(Vec::new(), None));
        let quad = Pending::quad_of(&base);
        for pipeline in [&*base, &quad] {
            pipeline.queue_state.store(MAKING, Ordering::Relaxed);
            assert!(!pipeline.release_if_unasked(true));
            assert!(!pipeline.warmed.load(Ordering::Relaxed));
            assert_eq!(pipeline.queue_state.load(Ordering::Relaxed), MAKING);

            pipeline.asked.store(0, Ordering::Relaxed);
            assert!(!pipeline.release_if_unasked(false));
            assert_eq!(pipeline.queue_state.load(Ordering::Relaxed), MAKING);

            pipeline.asked.store(u64::MAX, Ordering::Relaxed);
            assert!(pipeline.release_if_unasked(false));
            assert!(pipeline.warmed.load(Ordering::Relaxed));
            assert_eq!(pipeline.queue_state.load(Ordering::Relaxed), NOT_QUEUED);
        }
    }

    #[test]
    fn preload_runs_only_when_asked_for() {
        assert!(!preload_asked(None));
        // `set LARP_PRELOAD=0 && larp ...` in cmd keeps the space before `&&`.
        for off in ["0", "0 ", " 0", "", " ", "off", "OFF", "false", "no"] {
            assert!(!preload_asked(Some(off)), "{off:?}");
        }
        for on in ["1", " 1 ", "on", "True", "yes"] {
            assert!(preload_asked(Some(on)), "{on:?}");
        }
    }

    #[test]
    fn flush_limit_reads_a_padded_number() {
        assert_eq!(flush_limit_s(None), PRELOAD_FLUSH_S);
        assert_eq!(flush_limit_s(Some("30")), 30);
        assert_eq!(flush_limit_s(Some("30 ")), 30);
        assert_eq!(flush_limit_s(Some("soon")), PRELOAD_FLUSH_S);
    }

    #[test]
    fn parse_wait_budget_handles_opt_in_values() {
        assert_eq!(parse_wait_budget(None), None);
        assert_eq!(parse_wait_budget(Some("")), None);
        assert_eq!(parse_wait_budget(Some("0")), None);
        assert_eq!(parse_wait_budget(Some(" 0 ")), None);
        assert_eq!(parse_wait_budget(Some("-5")), None);
        assert_eq!(parse_wait_budget(Some("invalid")), None);
        assert_eq!(parse_wait_budget(Some("8")), Some(Duration::from_millis(8)));
        assert_eq!(parse_wait_budget(Some(" 12 ")), Some(Duration::from_millis(12)));
    }

    #[test]
    fn default_workers_are_capped_by_memory_and_never_exceed_the_processors_share() {
        // 12 threads: 9 by the processors, 8 with 32 GiB (reported as 31).
        assert_eq!(default_workers_for(12, Some(31)), 9);
        assert_eq!(default_workers_for(12, Some(32)), 9);
        assert_eq!(default_workers_for(24, Some(31)), 12);
        assert_eq!(default_workers_for(12, Some(15)), 4);
        assert_eq!(default_workers_for(12, Some(23)), 6);
        assert_eq!(default_workers_for(12, Some(63)), 9);
        assert_eq!(default_workers_for(12, None), 8);
        // A large PC keeps what it had without the cap.
        assert_eq!(default_workers_for(32, Some(63)), 16);
        assert_eq!(default_workers_for(32, Some(127)), 24);
        assert_eq!(default_workers_for(64, Some(255)), 24);
        // Never fewer than 2, and memory never raises the count.
        assert_eq!(default_workers_for(1, Some(7)), 2);
        assert_eq!(default_workers_for(4, Some(127)), 3);
    }

    fn pending(stage: &'static str, name: &str) -> Arc<Pending> {
        let shader = Arc::new(Shader {
            stage,
            hash: name.to_owned(),
            container: Default::default(),
            translated: OnceLock::new(),
            quad: OnceLock::new(),
        });
        Arc::new(Pending::new(vec![shader], None))
    }

    fn drained(queue: &mut Queue) -> Vec<String> {
        std::iter::from_fn(|| queue.pop()).map(|(p, _)| p.shaders[0].hash.clone()).collect()
    }

    #[test]
    fn queue_makes_asked_first_then_compute_then_graphics() {
        let mut queue = Queue::new();
        let [v1, c1, v2, c2] =
            [pending("vertex", "v1"), pending("compute", "c1"), pending("vertex", "v2"), pending("compute", "c2")];
        for p in [&v1, &c1, &v2, &c2] {
            assert_eq!(queue.push(p, QUEUED), Some(true));
        }
        // Queued again changes nothing; asked for, it goes ahead of all.
        assert_eq!(queue.push(&v1, QUEUED), None);
        assert_eq!(queue.push(&v2, REQUESTED), Some(false));
        assert_eq!(drained(&mut queue), ["v2", "c1", "c2", "v1"]);
        assert_eq!(v1.queue_state.load(Ordering::Relaxed), MAKING);
    }

    #[test]
    fn queue_makes_those_expected_after_the_asked_and_an_ask_takes_one_over() {
        let mut queue = Queue::new();
        let [v1, v2, v3, c1] =
            [pending("vertex", "v1"), pending("vertex", "v2"), pending("vertex", "v3"), pending("compute", "c1")];
        queue.push(&v1, QUEUED);
        queue.push(&c1, QUEUED);
        for p in [&v2, &v3] {
            p.queue_state.store(AHEAD, Ordering::Relaxed);
            queue.ahead.push_back(p.clone());
        }
        // An ask for one to make ahead counts it among the waiting, as new.
        assert_eq!(queue.push(&v3, REQUESTED), Some(true));
        let order: Vec<(String, bool)> =
            std::iter::from_fn(|| queue.pop()).map(|(p, ahead)| (p.shaders[0].hash.clone(), ahead)).collect();
        let named = |name: &str, ahead: bool| (name.to_owned(), ahead);
        assert_eq!(order, [named("v3", false), named("v2", true), named("c1", false), named("v1", false)]);
    }

    #[test]
    fn the_making_ahead_is_off_unless_set_to_1_or_on() {
        assert!(!parse_ahead(None));
        assert!(parse_ahead(Some(" 1 ")));
        assert!(parse_ahead(Some("ON")));
        assert!(!parse_ahead(Some("0")));
        assert!(!parse_ahead(Some("off")));
    }

    #[test]
    fn the_variants_are_made_ahead_and_kept_unless_set_to_blob_or_off() {
        assert_eq!(parse_variants_ahead(None), VARIANTS_OFF);
        assert_eq!(parse_variants_ahead(Some("1")), VARIANTS_KEPT);
        assert_eq!(parse_variants_ahead(Some("anything")), VARIANTS_KEPT);
        assert_eq!(parse_variants_ahead(Some(" Blob ")), VARIANTS_BLOB);
        assert_eq!(parse_variants_ahead(Some("0")), VARIANTS_OFF);
        assert_eq!(parse_variants_ahead(Some("OFF")), VARIANTS_OFF);
    }

    #[test]
    fn what_is_kept_on_a_guess_stays_within_its_room_by_the_blobs_it_is_made_with() {
        // (The two are the queue's: no other test of this process may be
        // between a start's setting of them and its workers.)
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        let before = [GUESS_ROOM.load(Ordering::Relaxed), GUESSED_BYTES.load(Ordering::Relaxed)];
        GUESS_ROOM.store(300 << 10, Ordering::Relaxed);
        GUESSED_BYTES.store(0, Ordering::Relaxed);
        assert!(guess_fits(100 << 10));
        // One of no known size counts as a mean one (128 KB).
        assert!(guess_fits(0));
        assert!(!guess_fits(100 << 10), "228 KB and 100 KB within 300 KB");
        assert_eq!(GUESSED_BYTES.load(Ordering::Relaxed), 228 << 10);
        assert!(guess_fits(72 << 10));
        assert!(!guess_fits(1));
        assert!(!guess_fits(u64::MAX));
        GUESS_ROOM.store(before[0], Ordering::Relaxed);
        GUESSED_BYTES.store(before[1], Ordering::Relaxed);
    }

    #[test]
    fn a_quad_mask_variant_is_waited_for_unless_set_to_0_or_off() {
        assert!(parse_quad_wait(None));
        assert!(parse_quad_wait(Some("1")));
        assert!(!parse_quad_wait(Some(" 0 ")));
        assert!(!parse_quad_wait(Some("OFF")));
    }

    #[test]
    fn queue_passes_over_one_a_title_thread_claimed() {
        let mut queue = Queue::new();
        let [a, b] = [pending("compute", "a"), pending("compute", "b")];
        queue.push(&a, QUEUED);
        queue.push(&b, QUEUED);
        a.queue_state.store(MAKING, Ordering::Relaxed);
        assert_eq!(drained(&mut queue), ["b"]);
    }

    #[test]
    fn hold_priority_switch_parses() {
        assert!(parse_raise_in_hold(Some("normal")));
        assert!(parse_raise_in_hold(Some(" 1 ")));
        assert_eq!(parse_raise_in_hold(Some("other")), RAISE_IN_HOLD_DEFAULT);
        assert!(!parse_raise_in_hold(Some("Below")));
        assert_eq!(parse_raise_in_hold(None), RAISE_IN_HOLD_DEFAULT);
    }

    #[test]
    fn the_hold_has_a_worker_for_each_processor_within_the_memory_and_the_extra_leave_after() {
        assert_eq!(hold_workers_for(12, Some(31)), 12);
        assert_eq!(hold_workers_for(12, Some(15)), 4);
        assert_eq!(hold_workers_for(12, Some(23)), 6);
        assert_eq!(hold_workers_for(16, Some(31)), 12);
        assert_eq!(hold_workers_for(32, Some(63)), 16);
        assert_eq!(hold_workers_for(64, Some(255)), 24);
        assert_eq!(hold_workers_for(1, None), 2);
        for (logical, ram) in [(1, None), (4, Some(7)), (12, Some(31)), (32, Some(127)), (128, Some(15))] {
            assert!(hold_workers_for(logical, ram) >= default_workers_for(logical, ram), "{logical} {ram:?}");
        }
        // Workers 0..9 stay; 9..12 leave once the hold is over, not before.
        assert!(!leaves(8, 9, false));
        assert!(!leaves(9, 9, true));
        assert!(leaves(9, 9, false));
        assert!(leaves(11, 9, false));
    }

    #[test]
    fn a_preload_run_leaves_when_the_writer_has_none_queued_or_at_its_limit() {
        let s = Duration::from_secs;
        assert!(!flushed(5, s(0), s(120)));
        assert!(!flushed(5, s(119), s(120)));
        assert!(flushed(5, s(120), s(120)));
        // Not in its first second: the last blobs may not be queued yet.
        assert!(!flushed(0, Duration::from_millis(500), s(120)));
        assert!(flushed(0, s(1), s(120)));
        assert!(flushed(0, s(0), s(0)));
    }

    #[test]
    fn a_wait_is_said_only_when_long_and_in_play() {
        assert!(long_in_play(LONG_WAIT, false));
        assert!(long_in_play(Duration::from_secs(5), false));
        assert!(!long_in_play(LONG_WAIT - Duration::from_millis(1), false));
        assert!(!long_in_play(Duration::from_secs(5), true));
    }

    #[test]
    fn workers_are_raised_only_while_the_title_is_held_and_only_if_asked() {
        assert!(raised_now(true, true));
        assert!(!raised_now(false, true));
        assert!(!raised_now(true, false));
        assert!(!raised_now(false, false));
    }

    #[test]
    fn upstreams_drawn_pipeline_switch_is_on_unless_opted_out() {
        assert!(parse_keep_drawn_pipelines(None));
        assert!(parse_keep_drawn_pipelines(Some("")));
        assert!(parse_keep_drawn_pipelines(Some("1")));
        assert!(parse_keep_drawn_pipelines(Some("on")));
        assert!(!parse_keep_drawn_pipelines(Some("0")));
        assert!(!parse_keep_drawn_pipelines(Some("off")));
        assert!(!parse_keep_drawn_pipelines(Some("FALSE")));
        assert!(!parse_keep_drawn_pipelines(Some(" no ")));
    }

    #[test]
    fn quad_mask_variants_skip_wait_budget_while_normal_pipelines_keep_dropped_once_guard() {
        let b = Some(Duration::from_millis(8));
        // Unset budget always keeps the default path.
        for lasting in [false, true] {
            for is_quad in [false, true] {
                for dropped_once in [false, true] {
                    assert_eq!(budgeted_wait(lasting, is_quad, dropped_once, None), BudgetedWait::DefaultPath);
                }
            }
        }
        // Lasting pipelines always keep the default wait path.
        assert_eq!(budgeted_wait(true, false, false, b), BudgetedWait::DefaultPath);
        assert_eq!(budgeted_wait(true, true, false, b), BudgetedWait::DefaultPath);
        // Non-lasting quad_mask variants skip spending wait budget (base fallback).
        assert_eq!(budgeted_wait(false, true, false, b), BudgetedWait::SkipQuadVariant);
        assert_eq!(budgeted_wait(false, true, true, b), BudgetedWait::SkipQuadVariant);
        // Normal non-lasting pipelines spend budget once, then fall back to DefaultPath.
        assert_eq!(
            budgeted_wait(false, false, false, b),
            BudgetedWait::Wait(Duration::from_millis(8))
        );
        assert_eq!(budgeted_wait(false, false, true, b), BudgetedWait::DefaultPath);
    }
}
