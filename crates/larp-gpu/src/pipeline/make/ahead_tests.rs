//! Released graphics pipelines made ahead of their first draw
//! ([`predict`]) against those made at it, on the layer's host device: a
//! draw is given the same pipeline either way, the ones expected are not
//! waited for, and what is made ahead and never asked for stays within its
//! room and is let go.

use super::kept_tests::{counts, drawn_with, given, released, settled, vertex_container};
use super::*;
use crate::pipeline::blobs;

/// The shaders of the fixture and the states of each.
const SHADERS: usize = 6;
const STATES: usize = 4;
// (Two starts' pipelines of a shader are still a family that is expected.)
const _: () = assert!(SHADERS > NEAR && STATES * 2 <= FAMILY_MOST);

/// One start's title pipelines, objects of their own: `[state][shader]`,
/// the order the fixture's title creates them in, so that those of one
/// shader are further apart than [`NEAR`] and each predictor has its own.
fn start() -> Vec<Arc<Pending>> {
    (0..STATES * SHADERS)
        .map(|at| {
            // v_mov_b32 v0, <shader>; v_mov_b32 v1, 1.0; exp pos0 v0, v0, v0, v1 done; s_endpgm
            let code = [0x7e00_0280 + (at % SHADERS) as u32, 0x7e02_02f2, 0xf800_08cf, 0x0100_0000, 0xbf81_0000];
            let shader = crate::pipeline::shader("vertex", &vertex_container(&code, 2));
            Arc::new(Pending::new(vec![shader], Some(GraphicsState::depth_only((at / SHADERS) as i32))))
        })
        .collect()
}

/// As a start leaves them: created in order, made for their blobs and released.
fn created_and_released(all: &[Arc<Pending>]) {
    for p in all {
        placed(p, 1);
        queue(p);
    }
    settled(all, released, "released");
    assert!(all.iter().all(|p| p.made.get().is_none()));
}

/// Waits until none of `sets` is with the workers: each is as it was
/// released or kept aside (not queued), or made.
fn idle(sets: &[&[Arc<Pending>]]) {
    let all: Vec<Arc<Pending>> = sets.iter().flat_map(|set| set.iter().cloned()).collect();
    let rests = |p: &Pending| p.queue_state.load(Ordering::Relaxed) == NOT_QUEUED || p.made.get().is_some();
    settled(&all, rests, "made ahead, or made");
}

/// Per predictor: queued, made and kept aside, found by their first ask, let go.
fn ahead_counts() -> [[u64; 4]; 2] {
    [BY_ORDER, BY_SHADER].map(|by| [A_QUEUED, A_MADE, A_HIT, A_LET_GO].map(|n| AHEAD_N[by][n].load(Ordering::Relaxed)))
}

/// Those kept aside now, and the bytes they count as; checked against
/// what each pipeline says of itself.
fn kept_aside(all: &[&[Arc<Pending>]]) -> (usize, u64) {
    let queue = QUEUE.lock().unwrap();
    let holding: Vec<&Arc<Pending>> =
        all.iter().flat_map(|set| set.iter()).filter(|p| p.ahead_made.lock().unwrap().is_some()).collect();
    assert_eq!(holding.len(), queue.pool.len(), "a pipeline holds one made ahead that is not among those kept aside");
    assert!(holding.iter().all(|p| p.pooled.load(Ordering::Relaxed) && p.made.get().is_none()));
    let bytes: u64 = holding
        .iter()
        .map(|p| crate::pipeline::created::counted(p.ahead_made.lock().unwrap().as_ref().unwrap().1))
        .sum();
    assert_eq!(bytes, queue.pool_bytes);
    (holding.len(), bytes)
}

#[test]
#[ignore = "requires the layer's host device (D3D12 with enhanced barriers)"]
fn released_pipelines_made_ahead_are_the_ones_first_draws_make_and_stay_within_their_room() {
    let all = STATES * SHADERS;
    // (On a machine without a GPU: the software adapter of `LARP_WARP_DLL`.)
    let _ = crate::host::test_adapter();
    larp_core::logging::init();
    crate::host::host().expect("the layer's host device");
    crate::shader_replace::open().expect("the shader replacements' folder, or LARP_SHADER_REPLACE=0");
    let dir = std::env::temp_dir().join(format!("larp-pipelines-ahead-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    blobs::use_pipeline_cache(dir.clone());
    assert_eq!(blobs::dir(), Some(&dir), "another test's pipeline cache is in use");
    assert_ne!(keep_budget(), 0, "LARP_PIPELINE_KEEP_MB=0 in the test's environment");
    assert!(!holding_input());

    // With the switch off: nothing is placed or expected, and every first
    // draw makes its pipeline or waits for it.
    AHEAD_IN_TEST.store(1, Ordering::Relaxed);
    let off = start();
    created_and_released(&off);
    assert!(KIN.lock().unwrap().is_none(), "pipelines were placed with the switch off");
    let before = counts();
    let at_draw: Vec<String> = off.iter().map(drawn_with).collect();
    let after = counts();
    assert_eq!(after[0] - before[0], all as u64, "first asks that found no pipeline");
    assert_eq!(after[1], before[1], "first asks that found one");
    assert!(after[2] - before[2] >= all as u64, "asks that waited");
    assert_eq!(ahead_counts(), [[0; 4]; 2]);
    assert_eq!(kept_aside(&[&off]), (0, 0));

    // With it on. The first draw of all still makes its own, and the
    // workers make those created next to it and those of its shader.
    AHEAD_IN_TEST.store(2, Ordering::Relaxed);
    let on = start();
    created_and_released(&on);
    let before = counts();
    assert_eq!(drawn_with(&on[0]), at_draw[0]);
    let after = counts();
    assert_eq!((after[0] - before[0], after[1] - before[1]), (1, 0));
    let next_to: Vec<usize> = (1..=NEAR).collect();
    let of_shader: Vec<usize> = (1..STATES).map(|state| state * SHADERS).collect();
    let expected: Vec<Arc<Pending>> = next_to.iter().chain(&of_shader).map(|&at| on[at].clone()).collect();
    settled(&expected, |p| p.pooled.load(Ordering::Relaxed), "made ahead and kept aside");
    idle(&[&on]);
    let (near, family) = (next_to.len() as u64, of_shader.len() as u64);
    assert_eq!(ahead_counts(), [[near, near, 0, 0], [family, family, 0, 0]]);
    assert_eq!(kept_aside(&[&on]).0, expected.len());
    assert!(on.iter().all(|p| p.made.get().is_some() == Arc::ptr_eq(p, &on[0])), "one made ahead stands as asked for");

    // Their first draws find them: no wait, none made by the asking
    // thread, and each is given what the draw with the switch off made.
    let before = counts();
    for &at in next_to.iter().chain(&of_shader) {
        let made = ready(&on[at]).expect("a pipeline made ahead is there at its first ask");
        assert_eq!(given(made), at_draw[at], "pipeline {at}");
    }
    let after = counts();
    assert_eq!(after[0], before[0], "first asks that found no pipeline");
    assert_eq!(after[1] - before[1], near + family, "first asks that found one");
    assert_eq!(after[2], before[2], "asks that waited");
    assert_eq!(after[3], before[3], "pipelines made by the asking thread");
    let found = ahead_counts();
    assert_eq!((found[BY_ORDER][2], found[BY_SHADER][2]), (near, family));

    // The rest of the start's draws, in any state the workers have them
    // in (kept aside, being made, waiting, not expected): the same.
    for (at, p) in on.iter().enumerate() {
        assert_eq!(drawn_with(p), at_draw[at], "pipeline {at}");
    }
    idle(&[&on]);
    assert_eq!(kept_aside(&[&on]), (0, 0), "every pipeline was asked for, and some are still kept aside");

    // Made ahead and never asked for: within the room, the oldest let go.
    let unasked = start();
    created_and_released(&unasked);
    assert_eq!(drawn_with(&unasked[0]), at_draw[0]);
    settled(&unasked[1..=NEAR], |p| p.pooled.load(Ordering::Relaxed), "made ahead and kept aside");
    idle(&[&unasked]);
    let (kept, bytes) = kept_aside(&[&on, &unasked]);
    assert_eq!(kept, expected.len());
    assert!(bytes <= ahead_room());
    // Room for half of them, then a first draw at the other end of the
    // start's creations has as many again made ahead.
    let room = bytes / 2;
    AHEAD_ROOM.store(room, Ordering::Relaxed);
    let let_go_before = ahead_counts().map(|by| by[3]);
    assert_eq!(drawn_with(&unasked[all - 1]), at_draw[all - 1]);
    settled(&unasked[all - 1 - NEAR..all - 1], |p| !released(p) || p.ahead_by.load(Ordering::Relaxed) != 0, "expected");
    idle(&[&unasked]);
    let (kept_now, bytes_now) = kept_aside(&[&on, &unasked]);
    assert!(bytes_now <= room, "{bytes_now} bytes kept aside in a room of {room}");
    assert!(kept_now < kept, "{kept_now} kept aside in half the room that held {kept}");
    let let_go: u64 = ahead_counts().iter().zip(let_go_before).map(|(by, before)| by[3] - before).sum();
    assert_eq!(let_go as usize, 2 * expected.len() - kept_now, "those let go and those kept aside are not all made ahead");
    // One let go is as a start left it, and its draw makes it as before.
    let gone: Vec<usize> = (1..all - 1)
        .filter(|&at| unasked[at].ahead_by.load(Ordering::Relaxed) != 0 && !unasked[at].pooled.load(Ordering::Relaxed))
        .collect();
    assert_eq!(gone.len(), let_go as usize);
    for &at in &gone {
        let p = &unasked[at];
        assert!(released(p) && p.made.get().is_none() && p.ahead_made.lock().unwrap().is_none(), "pipeline {at}");
    }
    let before = counts();
    assert_eq!(drawn_with(&unasked[gone[0]]), at_draw[gone[0]]);
    let after = counts();
    assert_eq!((after[0] - before[0], after[1] - before[1]), (1, 0));
    idle(&[&unasked]);
    assert!(kept_aside(&[&on, &unasked]).1 <= room);

    say_asks();
    blobs::end();
    let _ = std::fs::remove_dir_all(&dir);
}
