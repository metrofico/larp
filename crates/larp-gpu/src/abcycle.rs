//! Switches the layer reads while it records, so they can change while the
//! title runs, and one run that compares each of them against itself
//! (`LARP_AB_CYCLE=<seconds>`; nothing otherwise).
//!
//! A switch here is off unless its variable is set (not empty, `0` or
//! `off`). With `LARP_AB_CYCLE` the run is cut into stretches of that many
//! seconds: every other stretch runs as the variables say (the base), and
//! each stretch between two of those runs with one switch the other way,
//! the switches in turn. A stretch's first frames are left out
//! ([`SETTLE`]: lists recorded before the change are still on their way),
//! and each stretch is one line: what was on, its frames, the times
//! between presents, and per frame the draws, the dispatches and the
//! counts below, which cost the recording threads an atomic add each and
//! the card nothing.
//!
//! A stretch with a switch changed is set against the mean of the base
//! stretches right before and after it, the scene the title showed around
//! it; where the draws of the three differ by more than [`SAME`] the title
//! showed something else and the pair is left out. After each round of
//! all the switches a line a switch says the pairs so far: the last such
//! lines of a log are the run's result.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, Once};

/// A switch: its variable, and whether it is on now (before the variables
/// are read, whether it is on where its variable is not set).
pub(crate) struct Switch {
    var: &'static str,
    what: &'static str,
    on: AtomicBool,
}

/// A title buffer barrier between two reads is not passed to the host
/// (`crate::barriers` `Read::trim`), where the entry names work before it.
/// On unless the variable says `0`: in a run of 2026-12-07 on the RX 9060 XT
/// under RADV that turned it on every eighth stretch of 20 s, the three
/// pairs of stretches with draws alike had the median time between presents
/// 1.39 ms shorter (4.3%); over the run's 82 stretches of 4,500 draws or
/// more, -0.69 +- 0.66 ms at equal draws.
pub(crate) const BARRIER_READS: usize = 0;
/// Likewise where the entry names all work before it.
pub(crate) const BARRIER_READS_ALL: usize = 1;
/// With `LARP_CARD_TIMES`, lists take no timestamps
/// (`crate::cardzones` `stamped`).
pub(crate) const STAMPS_PAUSED: usize = 2;
/// The pass over the heap's buffer views asks every watched range whether
/// a change met it (`crate::draw`'s `Watched` finds them in order
/// otherwise, where the changes are few).
pub(crate) const HEAP_PASS_OLD: usize = 3;
/// The title's `ExecuteCommandLists` returns once its lists are taken and
/// a thread of the layer's prepares and sends them (`crate::queue`
/// `posting`). Read at each call; a call made after a change waits for
/// those posted before it. On unless the variable says `0`: in the same run
/// of 2026-12-07, three pairs of stretches with draws alike had the median
/// time between presents 1.25 ms shorter (3.6%); over the 82 stretches,
/// -0.76 +- 0.65 ms at equal draws.
pub(crate) const SUBMIT_ASYNC: usize = 4;
const SWITCHES: usize = 5;
static SWITCH: [Switch; SWITCHES] = [
    Switch {
        var: "LARP_BARRIER_SKIP_READS",
        what: "the title's buffer barriers between two reads are not passed on (those naming the work before them)",
        on: AtomicBool::new(true),
    },
    Switch {
        var: "LARP_BARRIER_SKIP_READS_ALL",
        what: "the title's buffer barriers between two reads are not passed on (those naming all work before them)",
        on: AtomicBool::new(false),
    },
    Switch {
        var: "LARP_CARD_TIMES_PAUSE",
        what: "with LARP_CARD_TIMES, the lists take no timestamps",
        on: AtomicBool::new(false),
    },
    Switch {
        var: "LARP_HEAP_PASS_OLD",
        what: "the pass over the heap's buffer views asks every watched range whether a change met it",
        on: AtomicBool::new(false),
    },
    Switch {
        var: "LARP_SUBMIT_ASYNC",
        what: "the title's submissions are prepared and sent by a thread of the layer's, its call returning at once",
        on: AtomicBool::new(true),
    },
];

/// The switches a cycle changes: those that change something in this run.
fn turns() -> Vec<usize> {
    (0..SWITCHES).filter(|&s| s != STAMPS_PAUSED || crate::cardzones::times()).collect()
}

/// Counts since the start, for a stretch's line: the title's buffer
/// barrier entries that order something, those of them between two reads
/// (naming work, naming all work), those passed to the host; the title's
/// barrier calls with an entry left to pass, and those of them recorded.
pub(crate) const ENTRIES: usize = 0;
pub(crate) const READS: usize = 1;
pub(crate) const READS_ALL: usize = 2;
pub(crate) const PASSED: usize = 3;
pub(crate) const CALLS: usize = 4;
pub(crate) const RECORDED: usize = 5;
const COUNTS: usize = 6;
static COUNT: [AtomicU64; COUNTS] = [const { AtomicU64::new(0) }; COUNTS];

#[inline(always)]
pub(crate) fn count(what: usize, n: u64) {
    COUNT[what].fetch_add(n, Relaxed);
}

/// Whether a variable turns its switch on.
fn asked(value: Option<&str>) -> bool {
    value.map(str::trim).is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("off"))
}

/// The switches as the variables say, once.
fn start() {
    static START: Once = Once::new();
    START.call_once(|| {
        for switch in &SWITCH {
            if let Ok(value) = std::env::var(switch.var) {
                switch.on.store(asked(Some(&value)), Relaxed);
            }
            let on = switch.on.load(Relaxed);
            tracing::info!(on, "perf: {} ({})", switch.what, switch.var);
        }
    });
}

/// Whether switch `switch` is on now.
#[inline]
pub(crate) fn on(switch: usize) -> bool {
    start();
    SWITCH[switch].on.load(Relaxed)
}

/// Frames at a stretch's start that are not counted.
const SETTLE: u32 = 30;
/// Draws a frame of two stretches that count as one scene: within this
/// share of each other.
const SAME: f64 = 0.15;

/// What a stretch measured.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stretch {
    /// Milliseconds between presents: median, 95th percentile.
    median: f64,
    high: f64,
    draws: f64,
}

/// A switch's pairs so far.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Pairs {
    pairs: u32,
    /// Left out: another scene.
    apart: u32,
    /// Sums over the pairs of the changed stretch less the base around
    /// it: median and 95th percentile in ms, the median as a share of the
    /// base's; and the pairs whose median was shorter.
    median: f64,
    high: f64,
    share: f64,
    shorter: u32,
}

impl Pairs {
    /// A stretch with the switch changed, between two of the base.
    fn add(&mut self, before: &Stretch, changed: &Stretch, after: &Stretch) {
        let base = |of: fn(&Stretch) -> f64| (of(before) + of(after)) / 2.0;
        let draws = base(|s| s.draws);
        let alike = |a: f64, b: f64| (a - b).abs() <= SAME * a.max(b);
        if !(alike(before.draws, after.draws) && alike(changed.draws, draws)) {
            self.apart += 1;
            return;
        }
        let median = base(|s| s.median);
        self.pairs += 1;
        self.median += changed.median - median;
        self.high += changed.high - base(|s| s.high);
        self.share += (changed.median - median) / median.max(1e-9);
        self.shorter += u32::from(changed.median < median);
    }
}

struct Cycle {
    seconds: f64,
    /// The switches as the variables say.
    base: [bool; SWITCHES],
    /// The stretch's number from 0: even ones are the base, odd ones have
    /// switch `number / 2 % SWITCHES` the other way.
    number: u64,
    began: std::time::Instant,
    settle: u32,
    /// Microseconds between presents, and the counts when the stretch's
    /// counted frames began: the layer's, draws, dispatches, passes
    /// opened and begun again.
    times: Vec<u32>,
    from: [u64; COUNTS + 4],
    before: Option<Stretch>,
    changed: Option<(usize, Stretch)>,
    pairs: [Pairs; SWITCHES],
    turns: Vec<usize>,
}

static CYCLE: Mutex<Option<Cycle>> = Mutex::new(None);

/// `LARP_AB_CYCLE`'s seconds (at least 5), if the run cycles.
fn seconds() -> Option<f64> {
    static SECONDS: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *SECONDS.get_or_init(|| {
        let seconds = std::env::var("LARP_AB_CYCLE").ok()?.trim().parse::<f64>().ok().filter(|s| *s > 0.0)?.max(5.0);
        tracing::info!(
            "A/B cycle (LARP_AB_CYCLE): stretches of {seconds:.0} s, every other one as the variables say, those between \
             with one switch the other way: {}",
            turns().iter().map(|&s| SWITCH[s].var).collect::<Vec<_>>().join(", ")
        );
        Some(seconds)
    })
}

fn counts() -> [u64; COUNTS + 4] {
    let mut all = [0; COUNTS + 4];
    for (to, from) in all.iter_mut().zip(&COUNT) {
        *to = from.load(Relaxed);
    }
    let [opened, resumed] = crate::passes::totals();
    all[COUNTS..].copy_from_slice(&[crate::draw::drawn(), crate::draw::dispatched(), opened, resumed]);
    all
}

/// The switch stretch `number` changes, if it is not one of the base: the
/// switches of `turns` in turn.
fn changes(number: u64, turns: &[usize]) -> Option<usize> {
    (number % 2 == 1).then(|| turns[(number / 2) as usize % turns.len()])
}

/// A frame was presented `us` microseconds after the one before.
pub(crate) fn frame(us: u32) {
    let Some(seconds) = seconds() else {
        return;
    };
    start();
    let mut cycle = CYCLE.lock().unwrap_or_else(|e| e.into_inner());
    let c = cycle.get_or_insert_with(|| Cycle {
        seconds,
        base: std::array::from_fn(|i| SWITCH[i].on.load(Relaxed)),
        number: 0,
        began: std::time::Instant::now(),
        settle: SETTLE,
        times: Vec::new(),
        from: [0; COUNTS + 4],
        before: None,
        changed: None,
        pairs: Default::default(),
        turns: turns(),
    });
    if c.settle > 0 {
        c.settle -= 1;
        if c.settle == 0 {
            c.from = counts();
        }
        return;
    }
    c.times.push(us);
    if c.began.elapsed().as_secs_f64() < c.seconds {
        return;
    }
    c.end();
}

impl Cycle {
    /// The stretch ends: its line, its pair, and the next one's switches.
    fn end(&mut self) {
        let frames = self.times.len() as f64;
        let now = counts();
        let per: Vec<f64> = now.iter().zip(&self.from).map(|(now, from)| (now - from) as f64 / frames).collect();
        self.times.sort_unstable();
        let at = |share: f64| f64::from(self.times[((self.times.len() - 1) as f64 * share).round() as usize]) / 1e3;
        let stretch = Stretch { median: at(0.5), high: at(0.95), draws: per[COUNTS] };
        let changed = changes(self.number, &self.turns);
        let label = match changed {
            None => "as the variables say".to_owned(),
            Some(s) => format!("{} {}", SWITCH[s].var, if self.base[s] { "off" } else { "on" }),
        };
        let passes = if crate::passes::on() {
            format!("; render passes {:.0}, begun again after a suspension {:.0}", per[COUNTS + 2], per[COUNTS + 3])
        } else {
            String::new()
        };
        tracing::info!(
            "A/B cycle (LARP_AB_CYCLE), stretch {}: {label}, {frames:.0} frames in {:.0} s: {:.2} ms between presents \
             (median), 95th percentile {:.2}; a frame: {:.0} draws, {:.0} dispatches; the title's buffer barrier entries \
             that order something {:.0} ({:.0} between two reads naming the work before them, {:.0} naming all work), \
             passed to the host {:.0}; its barrier calls with an entry to pass {:.0}, recorded {:.0}{passes}",
            self.number,
            self.began.elapsed().as_secs_f64(),
            stretch.median,
            stretch.high,
            stretch.draws,
            per[COUNTS + 1],
            per[ENTRIES],
            per[READS],
            per[READS_ALL],
            per[PASSED],
            per[CALLS],
            per[RECORDED],
        );
        match changed {
            Some(s) => self.changed = Some((s, stretch)),
            None => {
                if let (Some(before), Some((s, changed))) = (self.before, self.changed.take()) {
                    self.pairs[s].add(&before, &changed, &stretch);
                }
                self.before = Some(stretch);
                // A round of all the switches is behind this stretch.
                if self.number > 0 && self.number.is_multiple_of(2 * self.turns.len() as u64) {
                    self.so_far();
                }
            }
        }
        self.number += 1;
        let next = changes(self.number, &self.turns);
        for (s, switch) in SWITCH.iter().enumerate() {
            switch.on.store(self.base[s] != (next == Some(s)), Relaxed);
        }
        self.times.clear();
        (self.began, self.settle) = (std::time::Instant::now(), SETTLE);
    }

    /// A line a switch: its pairs so far.
    fn so_far(&self) {
        for &s in &self.turns {
            let p = &self.pairs[s];
            let n = f64::from(p.pairs.max(1));
            tracing::info!(
                "A/B cycle so far (LARP_AB_CYCLE), {} {} against the stretches before and after it: {} pairs in one \
                 scene ({} left out, their draws more than {:.0}% apart): the median time between presents {:+.2} ms \
                 ({:+.1}%), the 95th percentile {:+.2} ms; the median shorter in {} of the pairs",
                SWITCH[s].var,
                if self.base[s] { "off" } else { "on" },
                p.pairs,
                p.apart,
                SAME * 100.0,
                p.median / n,
                p.share / n * 100.0,
                p.high / n,
                p.shorter,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Pairs, Stretch, asked, changes};

    #[test]
    fn a_switch_is_off_unless_its_variable_says_on() {
        for off in [None, Some(""), Some("0"), Some(" 0 "), Some("off"), Some("OFF")] {
            assert!(!asked(off), "{off:?}");
        }
        assert!(asked(Some("1")));
        assert!(asked(Some("on")));
    }

    #[test]
    fn every_other_stretch_is_the_base_and_the_switches_take_turns() {
        let turns = [0, 2];
        let said: Vec<_> = (0..6).map(|n| changes(n, &turns)).collect();
        assert_eq!(said, [None, Some(0), None, Some(2), None, Some(0)]);
    }

    #[test]
    fn a_pair_is_the_changed_stretch_less_the_base_around_it() {
        let s = |median, draws| Stretch { median, high: median * 2.0, draws };
        let mut p = Pairs::default();
        p.add(&s(30.0, 1000.0), &s(27.0, 1050.0), &s(32.0, 1100.0));
        assert_eq!((p.pairs, p.apart, p.shorter), (1, 0, 1));
        assert!((p.median + 4.0).abs() < 1e-9 && (p.high + 8.0).abs() < 1e-9);
        assert!((p.share + 4.0 / 31.0).abs() < 1e-9);
        // Another scene around it, or in it: left out.
        p.add(&s(30.0, 1000.0), &s(27.0, 1000.0), &s(32.0, 2000.0));
        p.add(&s(30.0, 1000.0), &s(27.0, 3000.0), &s(32.0, 1000.0));
        assert_eq!((p.pairs, p.apart), (1, 2));
    }
}
