//! The quad mask variants a start makes with no draw of any run asking
//! ([`variants_ahead`]) and the pipelines a seed list names
//! (`created::seed`), on the layer's host device: what a draw is given is
//! the pipeline its own ask makes, and it neither waits for it nor makes it.

use super::kept_tests::{counts, drawn_with, given, pending, record, released, settled};
use super::*;
use crate::pipeline::{blobs, created};

/// The fixture's title pipelines, by the depth bias that tells them apart:
/// `LISTED` has its variant asked for in the first run, `OFF` in the start
/// with the switch off, `BLOB` in the start that makes the variants for
/// their blobs alone, `KEPT` in the start that keeps them; `NEVER` have
/// theirs asked for by no draw of the install.
const LISTED: i32 = 0;
const OFF: i32 = 1;
const BLOB: std::ops::Range<i32> = 2..6;
const KEPT: std::ops::Range<i32> = 6..10;
const NEVER: std::ops::Range<i32> = 10..12;
const ALL: std::ops::Range<i32> = 0..12;

fn v(n: usize) -> u64 {
    VARIANTS[n].load(Ordering::Relaxed)
}

fn made(p: &Pending) -> bool {
    matches!(p.made.get(), Some(Some(_)))
}

fn written() {
    blobs::save_created();
    let until = Instant::now() + Duration::from_secs(120);
    while blobs::queued_writes() > 0 {
        assert!(Instant::now() < until, "the blobs' writer did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn listed_and_queued() {
    let until = Instant::now() + Duration::from_secs(120);
    while !LISTED_QUEUED.load(Ordering::Relaxed) {
        assert!(Instant::now() < until, "the listed pipelines were not queued");
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The next start of the install, with the switch as `mode`: no pipeline
/// yet, the lists read and their pipelines queued. The fixture's, as the
/// title's creations of them would find them.
fn start(mode: u8) -> Vec<Arc<Pending>> {
    written();
    VARIANTS_IN_TEST.store(mode + 1, Ordering::Relaxed);
    *SHARED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    LISTED_QUEUED.store(false, Ordering::Relaxed);
    super::listed();
    listed_and_queued();
    let all: Vec<Arc<Pending>> = ALL
        .map(|bias| shared(Pending::new(pending(bias).shaders.clone(), Some(GraphicsState::depth_only(bias)))))
        .collect();
    assert!(all.iter().all(|p| p.listed.load(Ordering::Relaxed)), "the start did not queue a listed creation");
    // All were drawn with in the first run: made and kept.
    settled(&all, made, "made");
    all
}

/// The variant of `p` as a draw's ask finds it.
fn variant(p: &Arc<Pending>) -> Arc<Pending> {
    shared(Pending::quad_of(p))
}

/// The variant of `p` as a draw's ask makes it where no start has: by the
/// call [`Pending::make`] makes a variant with.
fn at_its_draw(p: &Pending) -> String {
    given(HostPipeline::new(&p.shaders, p.graphics.as_deref(), true).as_ref().expect("the fixture's variant"))
}

#[test]
#[ignore = "requires the layer's host device (D3D12 with enhanced barriers)"]
fn quad_mask_variants_made_at_the_start_and_seeded_pipelines_are_the_ones_first_draws_make_and_are_not_waited_for() {
    // (On a machine without a GPU: the software adapter of `LARP_WARP_DLL`.)
    let _ = crate::host::test_adapter();
    larp_core::logging::init();
    crate::host::host().expect("the layer's host device");
    crate::shader_replace::open().expect("the shader replacements' folder, or LARP_SHADER_REPLACE=0");
    let dir = std::env::temp_dir().join(format!("larp-variants-ahead-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    blobs::use_pipeline_cache(dir.clone());
    assert_eq!(blobs::dir(), Some(&dir), "another test's pipeline cache is in use");
    assert_ne!(keep_budget(), 0, "LARP_PIPELINE_KEEP_MB=0 in the test's environment");
    assert!(created::seed().is_none(), "a seed list is read in the test's environment");
    let at = |bias: i32| (bias - ALL.start) as usize;

    // The install's first run: the title creates the pipelines, they are
    // made for their blobs and released, and each is drawn with. One has
    // its variant asked for, as before: listed for the next start.
    let first: Vec<_> = ALL.map(pending).collect();
    for (p, bias) in first.iter().zip(ALL) {
        created::note(p.key(), &record(&p.shaders, bias), &p.shaders);
        queue(p);
    }
    settled(&first, released, "released");
    let whole: Vec<String> = first.iter().map(drawn_with).collect();
    let masked_listed = drawn_with(&Arc::new(Pending::quad_of(&first[at(LISTED)])));
    drop(first);

    // A start with the switch off: as before. No variant but the listed
    // one is made or queued, and a variant's first ask waits for it.
    let queued_before = v(V_QUEUED);
    let all = start(VARIANTS_OFF);
    let listed_variant = variant(&all[at(LISTED)]);
    assert!(listed_variant.listed.load(Ordering::Relaxed) && !listed_variant.ahead_variant.load(Ordering::Relaxed));
    settled(std::slice::from_ref(&listed_variant), made, "made");
    assert_eq!(drawn_with(&listed_variant), masked_listed);
    for p in &all[at(OFF)..] {
        let variant = variant(p);
        assert!(!variant.ahead_variant.load(Ordering::Relaxed) && !variant.listed.load(Ordering::Relaxed));
        assert_eq!(variant.queue_state.load(Ordering::Relaxed), NOT_QUEUED, "a variant no list has is queued, the switch off");
        assert!(variant.made.get().is_none());
    }
    assert_eq!(v(V_QUEUED), queued_before, "variants made ahead with the switch off");
    let off = variant(&all[at(OFF)]);
    assert_eq!(off.kind_now(), KIND_QUAD_NEW);
    let (before, misses) = (counts(), v(V_MISS));
    let masked_off = drawn_with(&off);
    assert!(counts()[2] > before[2], "the variant's first ask waited");
    assert_eq!(v(V_MISS), misses + 1);
    // (And the call the references below are made by is that ask's.)
    assert_eq!(at_its_draw(&all[at(OFF)]), masked_off);
    assert_ne!(masked_off, whole[at(OFF)], "the variant is a pipeline of its own");
    drop((all, listed_variant, off));

    // A start that makes the variants for their blobs alone: the workers
    // compile those no list has and release them, as any pipeline nothing
    // asked for. A first ask makes its own then, from that blob.
    let (queued_before, blob_before, totals_before) = (v(V_QUEUED), v(V_BLOB), blobs::totals());
    let all = start(VARIANTS_BLOB);
    let ahead: Vec<Arc<Pending>> = all[at(BLOB.start)..].iter().map(variant).collect();
    assert!(ahead.iter().all(|p| p.ahead_variant.load(Ordering::Relaxed)), "a variant no list has was not queued");
    settled(&ahead, released, "released");
    assert!(ahead.iter().all(|p| p.made.get().is_none() && !p.wanted.load(Ordering::Relaxed)));
    assert_eq!(v(V_QUEUED) - queued_before, ahead.len() as u64);
    assert_eq!(v(V_BLOB) - blob_before, ahead.len() as u64);
    // (The two with a listed variant are not among them.)
    for bias in [LISTED, OFF] {
        let listed = variant(&all[at(bias)]);
        assert!(listed.listed.load(Ordering::Relaxed) && !listed.ahead_variant.load(Ordering::Relaxed));
        settled(std::slice::from_ref(&listed), made, "made");
    }
    let totals = blobs::totals();
    assert_eq!(totals[1] - totals_before[1], ahead.len() as u64, "pipelines the start compiled: the variants no list had");
    let (before, at_ask) = (counts(), v(V_AT_ASK));
    let from_blob: Vec<String> = BLOB.map(|bias| {
        let variant = variant(&all[at(bias)]);
        assert_eq!(variant.kind_now(), KIND_QUAD_AHEAD);
        drawn_with(&variant)
    }).collect();
    assert_eq!(v(V_AT_ASK) - at_ask, BLOB.len() as u64);
    assert!(counts()[2] - before[2] >= BLOB.len() as u64, "asks that waited");
    let after = blobs::totals();
    assert_eq!(after[1], totals[1], "a variant made ahead for its blob was compiled at its draw");
    assert_eq!(after[0] - totals[0], BLOB.len() as u64, "variants made at their draws with the blobs made ahead");
    // What an ask makes of each with no start before it.
    let at_draw: Vec<String> = all.iter().map(|p| at_its_draw(p)).collect();
    assert_eq!(at_draw[at(OFF)], masked_off);
    assert_eq!(from_blob, at_draw[at(BLOB.start)..at(BLOB.end)]);
    drop((all, ahead));

    // A start that keeps them: those no list has yet are made by the
    // workers and kept, and their first asks find them: no wait, none made
    // by the asking thread, no pipeline created at the draw, and what each
    // is given is what its ask makes.
    let (queued_before, kept_before, totals_before) = (v(V_QUEUED), v(V_KEPT), blobs::totals());
    let all = start(VARIANTS_KEPT);
    let listed: Vec<Arc<Pending>> = all[..at(BLOB.end)].iter().map(variant).collect();
    assert!(listed.iter().all(|p| !p.ahead_variant.load(Ordering::Relaxed)), "a listed variant is made ahead");
    settled(&listed, made, "made");
    let ahead: Vec<Arc<Pending>> = all[at(KEPT.start)..].iter().map(variant).collect();
    assert!(ahead.iter().all(|p| p.ahead_variant.load(Ordering::Relaxed) && p.guessed.load(Ordering::Relaxed)));
    settled(&ahead, made, "made");
    assert_eq!(v(V_QUEUED) - queued_before, ahead.len() as u64);
    assert_eq!(v(V_KEPT) - kept_before, ahead.len() as u64);
    let totals = blobs::totals();
    assert_eq!(totals[1], totals_before[1], "a start compiled a pipeline whose blob an earlier one left");
    let (before, found) = (counts(), v(V_FOUND));
    let kept: Vec<String> = KEPT.map(|bias| drawn_with(&ahead[at(bias) - at(KEPT.start)])).collect();
    let after = counts();
    assert_eq!(after[0], before[0], "first asks that found no pipeline");
    assert_eq!(after[1] - before[1], KEPT.len() as u64, "first asks that found one");
    assert_eq!(after[2..], before[2..], "asks that waited, or made their pipeline");
    assert_eq!(blobs::totals()[..2], totals[..2], "a pipeline was created at a variant's draw");
    assert_eq!(v(V_FOUND) - found, KEPT.len() as u64);
    assert_eq!(kept, at_draw[at(KEPT.start)..at(KEPT.end)], "a variant made ahead is not the one its draw makes");
    // (Asked for now: listed for the next start, as any variant.)
    written();
    assert!(KEPT.into_iter().all(|bias| created::quads().contains(all[at(bias)].key())));
    assert!(NEVER.into_iter().all(|bias| !created::quads().contains(all[at(bias)].key())));

    // One kept on a guess whose blob is past the room is released, its
    // blob for its draw, and that draw is given the same.
    let over = v(V_OVER);
    let base = pending(ALL.end);
    queue(&base);
    settled(std::slice::from_ref(&base), released, "released");
    drawn_with(&base);
    let past = Arc::new(Pending::quad_of(&base));
    past.ahead_variant.store(true, Ordering::Relaxed);
    past.guessed.store(true, Ordering::Relaxed);
    {
        let _queue = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
        GUESS_ROOM.store(GUESSED_BYTES.load(Ordering::Relaxed), Ordering::Relaxed);
    }
    want(&past);
    queue(&past);
    settled(std::slice::from_ref(&past), released, "released");
    assert!(past.made.get().is_none() && !past.wanted.load(Ordering::Relaxed));
    assert_eq!(v(V_OVER), over + 1);
    assert_eq!(drawn_with(&past), at_its_draw(&base));
    drop((all, listed, ahead, base, past));

    // Another install's first run, with this one's lists as its seed: it
    // has no list of creations, so every pipeline comes from the title's
    // creation of it. Those the seed names are kept as they are made, the
    // variants it lists are made with them and the variants no list has
    // made ahead; the pipeline it does not name is released as before.
    written();
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    let seed = larp_core::pipeline_seed::of_lists(
        &read(larp_core::pipeline_seed::DRAWN_LIST),
        &read(larp_core::pipeline_seed::QUADS_LIST),
    );
    assert_eq!(seed.passed_over, 0);
    assert!(seed.drawn.len() > ALL.len() && seed.quads.len() >= NEVER.start as usize);
    let seed_file = dir.join("seed-of-the-first-install.txt");
    std::fs::write(&seed_file, larp_core::pipeline_seed::text(&seed)).unwrap();
    for entry in std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.path() != seed_file && e.path().is_file()) {
        std::fs::remove_file(entry.path()).unwrap();
    }
    created::forget();
    let mut listed = 0;
    created::visit_list(|_| listed += 1);
    assert!(listed == 0 && created::drawn().is_empty() && created::quads().is_empty());
    // SAFETY: the test is alone in its process (the workflow runs it so),
    // and the layer's threads read the variable only in `listed`, below.
    unsafe { std::env::set_var("LARP_PIPELINE_SEED", &seed_file) };
    assert_eq!(created::seed().map(|(seed, _)| seed).as_ref(), Some(&seed));
    VARIANTS_IN_TEST.store(VARIANTS_KEPT + 1, Ordering::Relaxed);
    *SHARED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    LISTED_QUEUED.store(false, Ordering::Relaxed);
    let (seeded_before, queued_before) = (SEEDED_N[S_KEPT].load(Ordering::Relaxed), v(V_QUEUED));
    // (The first creation starts the reading of the lists, on a thread of
    // its own: the others come before, while and after the seed is read.)
    let title = |bias: i32| super::created(Pending::new(pending(bias).shaders.clone(), Some(GraphicsState::depth_only(bias))));
    let all: Vec<Arc<Pending>> = ALL.map(title).collect();
    let unnamed = title(ALL.end + 1);
    listed_and_queued();
    assert!(all.iter().all(|p| !p.listed.load(Ordering::Relaxed)), "the install has a list of creations");
    settled(&all, made, "made");
    assert!(all.iter().all(|p| p.guessed.load(Ordering::Relaxed) && p.asked.load(Ordering::Relaxed) == u64::MAX));
    settled(std::slice::from_ref(&unnamed), released, "released");
    assert!(unnamed.made.get().is_none(), "a pipeline no list names is kept");
    let listed: Vec<Arc<Pending>> = all[..at(NEVER.start)].iter().map(variant).collect();
    assert!(listed.iter().all(|p| p.listed.load(Ordering::Relaxed) && !p.ahead_variant.load(Ordering::Relaxed)));
    let ahead: Vec<Arc<Pending>> = all[at(NEVER.start)..].iter().map(variant).collect();
    assert!(ahead.iter().all(|p| p.ahead_variant.load(Ordering::Relaxed)), "a seeded pipeline's variant is not made ahead");
    settled(&listed, made, "made");
    settled(&ahead, made, "made");
    assert_eq!(v(V_QUEUED) - queued_before, ahead.len() as u64);
    assert!(SEEDED_N[S_KEPT].load(Ordering::Relaxed) - seeded_before >= all.len() as u64);
    let (before, totals, found) = (counts(), blobs::totals(), SEEDED_N[S_FOUND].load(Ordering::Relaxed));
    let seeded: Vec<String> = all.iter().map(drawn_with).collect();
    let seeded_variants: Vec<String> = listed.iter().chain(&ahead).map(drawn_with).collect();
    let after = counts();
    assert_eq!(after[0], before[0], "first asks that found no pipeline");
    assert_eq!(after[1] - before[1], 2 * all.len() as u64, "first asks that found one");
    assert_eq!(after[2..], before[2..], "asks that waited, or made their pipeline");
    assert_eq!(blobs::totals()[..2], totals[..2], "a pipeline was created at a draw");
    assert_eq!(SEEDED_N[S_FOUND].load(Ordering::Relaxed) - found, all.len() as u64);
    assert_eq!(seeded, whole, "a seeded pipeline is not the one its first draw made");
    assert_eq!(seeded_variants, at_draw, "a seeded pipeline's variant is not the one its draw makes");
    // The install's own lists are its own draws, not the seed: what it
    // drew with, and none of what the seed named and it did not.
    written();
    let own: Vec<String> = created::drawn().into_iter().map(|(key, _)| key).collect();
    assert_eq!(own.len(), 2 * all.len());
    assert!(all.iter().chain(&listed).chain(&ahead).all(|p| own.iter().any(|key| key == p.key())));

    say_asks();
    // SAFETY: as above.
    unsafe { std::env::remove_var("LARP_PIPELINE_SEED") };
    blobs::end();
    let _ = std::fs::remove_dir_all(&dir);
}
