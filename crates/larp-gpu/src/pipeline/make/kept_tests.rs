//! The graphics pipelines a start keeps for the draws of earlier runs
//! ([`want`]) against those made at their first draw, on the layer's host
//! device: what a draw is given is the same pipeline either way, and only
//! the second kind is waited for.

use super::*;
use crate::pipeline::{blobs, created};

fn write_word(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_qword(bytes: &mut [u8], at: usize, value: u64) {
    bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

/// A console container with a vertex program of `code` and one output, the
/// position: as `larp-shader/tests/page_boundaries` builds its compute one.
pub(super) fn vertex_container(code: &[u32], vgprs: u16) -> Vec<u8> {
    const RECORD: usize = 0x68;
    const STAGE_DATA: usize = RECORD + 0x54;
    const CODE: usize = STAGE_DATA + 0x18c;
    let mut payload = vec![0; CODE];
    write_qword(&mut payload, 0, 6);
    for slot in [0x08, 0x10, 0x18, 0x20, 0x30, 0x48, 0x60] {
        write_qword(&mut payload, slot, 0xDEAD_BEEF_DEAD_BEEF);
    }
    write_qword(&mut payload, 0x28, RECORD as u64);
    write_qword(&mut payload, RECORD, CODE as u64);
    write_qword(&mut payload, RECORD + 8, (code.len() * 4) as u64);
    write_word(&mut payload, RECORD + 0x14, 1 << 5);
    write_word(&mut payload, RECORD + 0x50, u32::from(vgprs));
    payload.extend(code.iter().flat_map(|word| word.to_le_bytes()));

    let mut fssm = b"FSSM".to_vec();
    fssm.extend(0x101_u32.to_le_bytes());
    fssm.extend((payload.len() as u64).to_le_bytes());
    fssm.extend(payload);
    let mut compressed = vec![0; zlib_rs::compress_bound(fssm.len())];
    let (packed, status) = zlib_rs::compress_slice(&mut compressed, &fssm, Default::default());
    assert_eq!(status, zlib_rs::ReturnCode::Ok);

    // The output signature: one row, the position, in register 0.
    let mut osg1 = Vec::new();
    osg1.extend(1u32.to_le_bytes());
    osg1.extend(8u32.to_le_bytes());
    for v in [0u32, 40, 0, 1, 3, 0] {
        osg1.extend(v.to_le_bytes());
    }
    osg1.extend([0xf, 0, 0, 0]);
    osg1.extend(0u32.to_le_bytes());
    osg1.extend(b"SV_Position\0");

    const OSG1_PART: usize = 40;
    let dxil_part = OSG1_PART + 8 + osg1.len();
    let part_data = dxil_part + 8;
    let xdat = part_data + 24;
    let native_blob = xdat + 24;
    let mut container = vec![0; native_blob];
    container[..4].copy_from_slice(b"DXBC");
    write_word(&mut container, 20, 1);
    write_word(&mut container, 28, 2);
    write_word(&mut container, 32, OSG1_PART as u32);
    write_word(&mut container, 36, dxil_part as u32);
    container[OSG1_PART..OSG1_PART + 4].copy_from_slice(b"OSG1");
    write_word(&mut container, OSG1_PART + 4, osg1.len() as u32);
    container[OSG1_PART + 8..dxil_part].copy_from_slice(&osg1);
    container[dxil_part..dxil_part + 4].copy_from_slice(b"DXIL");
    // A vertex program of shader model 6.6.
    write_word(&mut container, part_data, 0x10066);
    container[part_data + 8..part_data + 12].copy_from_slice(b"DXIL");
    write_word(&mut container, part_data + 12, 0x106);
    container[xdat..xdat + 4].copy_from_slice(b"XDAT");
    write_word(&mut container, xdat + 4, 1);
    write_word(&mut container, xdat + 8, 0x24);
    write_word(&mut container, xdat + 12, 0x0d);
    write_word(&mut container, xdat + 16, (native_blob - part_data) as u32);
    write_word(&mut container, xdat + 20, (24 + packed.len()) as u32);
    container.extend(b"XBCH");
    container.extend(3_u32.to_le_bytes());
    container.extend((packed.len() as u64).to_le_bytes());
    container.extend((fssm.len() as u64).to_le_bytes());
    container.extend_from_slice(packed);
    let size = container.len().next_multiple_of(4);
    container.resize(size, 0);
    write_word(&mut container, 24, size as u32);
    write_word(&mut container, dxil_part + 4, (size - part_data) as u32);
    write_word(&mut container, part_data + 4, ((size - part_data) / 4) as u32);
    container
}

/// A title pipeline of its own object, as each start has them: the vertex
/// program alone, its state told from the others' by `bias`.
pub(super) fn pending(bias: i32) -> Arc<Pending> {
    // v_mov_b32 v0, 0; v_mov_b32 v1, 1.0; exp pos0 v0, v0, v0, v1 done; s_endpgm
    let code = [0x7e00_0280, 0x7e02_02f2, 0xf800_08cf, 0x0100_0000, 0xbf81_0000];
    let shader = crate::pipeline::shader("vertex", &vertex_container(&code, 2));
    Arc::new(Pending::new(vec![shader], Some(GraphicsState::depth_only(bias))))
}

/// The list's record of the creation of [`pending`]'s pipeline, as the
/// title's stream gives it: its shaders, then the topology, the depth
/// format and the rasterizer, each a subobject with its data at +4.
pub(super) fn record(shaders: &[Arc<Shader>], bias: i32) -> created::Record {
    use windows::Win32::Graphics::Direct3D12::*;
    let rasterizer = D3D12_RASTERIZER_DESC {
        FillMode: D3D12_FILL_MODE_SOLID,
        CullMode: D3D12_CULL_MODE_BACK,
        DepthClipEnable: true.into(),
        DepthBias: bias,
        ..Default::default()
    };
    // SAFETY: a structure of plain numbers, read as its bytes.
    let rasterizer = unsafe {
        std::slice::from_raw_parts((&raw const rasterizer).cast::<u8>(), size_of::<D3D12_RASTERIZER_DESC>())
    };
    let depth_format = windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_D32_FLOAT.0;
    let mut record = created::Record::new(true);
    shaders.iter().for_each(|s| record.shader(s));
    for (kind, data) in [
        (14u32, &D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE.0.to_le_bytes()[..]),
        (16, &depth_format.to_le_bytes()[..]),
        (10, rasterizer),
    ] {
        let mut subobject = kind.to_le_bytes().to_vec();
        subobject.extend_from_slice(data);
        // SAFETY: a whole subobject of `kind`.
        unsafe { record.subobject(kind, subobject.as_ptr(), subobject.len()) };
    }
    record
}

/// Waits for the workers to have brought every one of `all` to `there`.
pub(super) fn settled(all: &[Arc<Pending>], there: impl Fn(&Pending) -> bool, what: &str) {
    let until = Instant::now() + Duration::from_secs(120);
    while let Some(p) = all.iter().find(|p| !there(p)) {
        assert!(
            Instant::now() < until,
            "the workers did not leave every pipeline {what}: one is {} (0 not queued, 1 queued, 2 to make ahead, 3 asked \
             for, 4 being made), made and released {}, kept {:?}",
            p.queue_state.load(Ordering::Relaxed),
            p.warmed.load(Ordering::Relaxed),
            p.made.get().map(Option::is_some),
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Made and released, or passed over for its blob: what a start leaves of
/// a graphics pipeline nothing asks for.
pub(super) fn released(p: &Pending) -> bool {
    p.warmed.load(Ordering::Relaxed) && p.queue_state.load(Ordering::Relaxed) == NOT_QUEUED
}

/// What a draw reads of the pipeline it is given.
pub(super) fn given(p: &HostPipeline) -> String {
    format!(
        "{} {} {} {:#x} {} {} {} {} {:#x} {} [{}]",
        p.compute,
        p.mesh,
        p.name,
        p.slots,
        p.inputs.len(),
        p.rects,
        p.state,
        p.samples,
        p.sample_mask,
        p.quad_stage,
        p.stages.iter().map(|s| format!("{:?} {}", s.shader, s.quad)).collect::<Vec<_>>().join(", "),
    )
}

/// Asks as a draw does, frame after frame, until the pipeline is there.
pub(super) fn drawn_with(p: &Arc<Pending>) -> String {
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        if let Some(made) = ready(p) {
            return given(made);
        }
        assert!(!matches!(p.made.get(), Some(None)), "the host made no pipeline of the fixture's vertex program");
        assert!(Instant::now() < until, "a pipeline a draw asked for was never made");
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub(super) fn counts() -> [u64; 4] {
    [
        FIRST_ASKS[0].load(Ordering::Relaxed),
        FIRST_ASKS[1].load(Ordering::Relaxed),
        ASK_WAITS[0].load(Ordering::Relaxed),
        MADE_HERE.load(Ordering::Relaxed),
    ]
}

#[test]
#[ignore = "requires the layer's host device (D3D12 with enhanced barriers)"]
fn pipelines_kept_for_earlier_runs_draws_are_the_ones_first_draws_make_and_are_not_waited_for() {
    const BURST: i32 = 32;
    // (On a machine without a GPU: the software adapter of `LARP_WARP_DLL`.)
    let _ = crate::host::test_adapter();
    larp_core::logging::init();
    crate::host::host().expect("the layer's host device");
    // (The translation asks for its replacements: none with `LARP_SHADER_REPLACE=0`.)
    crate::shader_replace::open().expect("the shader replacements' folder, or LARP_SHADER_REPLACE=0");
    let dir = std::env::temp_dir().join(format!("larp-kept-pipelines-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    blobs::use_pipeline_cache(dir.clone());
    assert_eq!(blobs::dir(), Some(&dir), "another test's pipeline cache is in use");
    assert_ne!(keep_budget(), 0, "LARP_PIPELINE_KEEP_MB=0 in the test's environment");

    // A first start: all made for their blobs before any draw, none kept.
    let first: Vec<_> = (0..BURST).map(pending).collect();
    first.iter().for_each(queue);
    settled(&first, released, "released");
    assert!(first.iter().all(|p| p.made.get().is_none()));
    // A burst of first draws, each with a pipeline of its own: every one
    // is waited for, or made by the thread that asks.
    let before = counts();
    let at_draw: Vec<String> = first.iter().map(drawn_with).collect();
    let after = counts();
    assert_eq!(after[0] - before[0], BURST as u64, "first asks that found no pipeline");
    assert_eq!(after[1], before[1], "first asks that found one");
    assert!(after[2] - before[2] >= BURST as u64, "asks that waited");

    // The next start as before the list of those drawn with: the same,
    // whether the pipelines are made again or passed over for their blobs.
    let second: Vec<_> = (0..BURST).map(pending).collect();
    second.iter().for_each(queue);
    settled(&second, released, "released");
    let before = counts();
    let at_draw_again: Vec<String> = second.iter().map(drawn_with).collect();
    let after = counts();
    assert_eq!(after[0] - before[0], BURST as u64);
    assert!(after[2] - before[2] >= BURST as u64);
    assert_eq!(at_draw_again, at_draw);

    // The next start with the list: made by the workers and kept, so the
    // same burst finds every pipeline there, and what it is given is what
    // the first draws made.
    let third: Vec<_> = (0..BURST).map(pending).collect();
    for p in &third {
        want(p);
        queue(p);
    }
    settled(&third, |p| p.made.get().is_some(), "made");
    let before = counts();
    let kept: Vec<String> = third.iter().map(drawn_with).collect();
    let after = counts();
    assert_eq!(after[0], before[0], "first asks that found no pipeline");
    assert_eq!(after[1] - before[1], BURST as u64, "first asks that found one");
    assert_eq!(after[2], before[2], "asks that waited");
    assert_eq!(after[3], before[3], "pipelines made by the asking thread");
    assert_eq!(kept, at_draw);

    // One the workers released before the list named it is made again.
    let late = vec![pending(BURST)];
    queue(&late[0]);
    settled(&late, released, "released");
    want(&late[0]);
    settled(&late, |p| p.made.get().is_some(), "made");
    assert!(matches!(late[0].made.get(), Some(Some(_))));

    // A quad mask variant, which the title names only at a draw: no start
    // has it made, its first ask is waited for as any pipeline's, and the
    // pipeline it is a variant of is named for the next start's list.
    let bases = vec![pending(BURST + 1), pending(BURST + 2)];
    bases.iter().for_each(queue);
    settled(&bases, released, "released");
    let whole: Vec<String> = bases.iter().map(drawn_with).collect();
    let variant = Arc::new(Pending::quad_of(&bases[0]));
    assert_eq!(variant.kind_now(), KIND_QUAD_NEW);
    let before = counts();
    let masked = drawn_with(&variant);
    assert!(counts()[2] > before[2], "the variant's first ask waited");
    assert_ne!(masked, whole[0], "the variant is a pipeline of its own");

    // With the switch off the first ask does not wait (the draw runs whole
    // meanwhile); a worker makes the variant, and it is the one a waiting
    // ask is given.
    let waited = given(HostPipeline::new(&bases[1].shaders, bases[1].graphics.as_deref(), true).as_ref().unwrap());
    QUAD_WAIT_IN_TEST.store(1, Ordering::Relaxed);
    let variant = Arc::new(Pending::quad_of(&bases[1]));
    let before = counts();
    assert!(ready(&variant).is_none(), "a variant not made was given at its first ask");
    assert_eq!(counts()[2..], before[2..], "the first ask waited, or made the variant itself");
    settled(std::slice::from_ref(&variant), |p| p.made.get().is_some(), "made");
    assert_eq!(given(ready(&variant).expect("the variant a worker made")), waited);
    QUAD_WAIT_IN_TEST.store(0, Ordering::Relaxed);

    // What the next start reads: the pipelines the draws asked for, in the
    // order they asked, once each; not the one no draw asked for.
    blobs::save_created();
    let variants = created::quads();
    assert!(bases.iter().all(|p| variants.contains(p.key())), "a variant asked for is not listed for the next start");
    let listed = created::drawn();
    let keys: Vec<&str> = listed.iter().map(|(key, _)| key.as_str()).collect();
    let asked = first.iter().chain(&bases).map(|p| p.key().to_owned()).collect::<Vec<_>>();
    assert_eq!(keys[..asked.len()], asked);
    let (wanted, _) = created::drawn_within(&listed, keep_budget());
    assert!(third.iter().all(|p| wanted.contains(p.key())));
    assert!(created::drawn_within(&listed, 0).0.is_empty());

    // The start after every shader was translated again. A blob's name is
    // the hash of the translation's DXIL, so no entry on disk has the name
    // of what that start makes: here, the entries are deleted. The list of
    // creations and the list of variants name pipelines by the title's
    // hashes and state (`key_of`), so they still name the same ones: the
    // workers compile the pipeline and its variant at the start, and the
    // variant's draw neither waits nor makes.
    let title = pending(BURST + 3);
    created::note(title.key(), &record(&title.shaders, BURST + 3), &title.shaders);
    queue(&title);
    settled(std::slice::from_ref(&title), released, "released");
    drawn_with(&title);
    let masked_first = drawn_with(&Arc::new(Pending::quad_of(&title)));
    blobs::save_created();
    let until = Instant::now() + Duration::from_secs(120);
    while blobs::queued_writes() > 0 {
        assert!(Instant::now() < until, "the blobs' writer did not finish");
        std::thread::sleep(Duration::from_millis(2));
    }
    let mut listed = false;
    created::visit_list(|l| listed |= l.key() == title.key());
    assert!(listed, "the creation is not listed under its pipeline's key");
    assert!(created::quads().contains(title.key()));
    let entries: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    // (An adapter with no identity to keep entries under has them in the
    // process alone, the software adapter of the build machines for one:
    // no start of this process is without them there, and what the start
    // compiled is checked only where entries were deleted.)
    let deleted = !entries.is_empty();
    if !deleted {
        println!("the blobs are kept in the process, not on disk: the start's compiles are not counted");
    }
    for folder in &entries {
        std::fs::remove_dir_all(folder).unwrap();
    }
    // (A start has no pipeline yet.)
    *SHARED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let before = blobs::totals();
    super::listed();
    let until = Instant::now() + Duration::from_secs(120);
    while !LISTED_QUEUED.load(Ordering::Relaxed) {
        assert!(Instant::now() < until, "the listed pipelines were not queued");
        std::thread::sleep(Duration::from_millis(2));
    }
    let shader = title.shaders.clone();
    let again = shared(Pending::new(shader, Some(GraphicsState::depth_only(BURST + 3))));
    let variant = shared(Pending::quad_of(&again));
    assert!(!Arc::ptr_eq(&again, &title), "the start was given the earlier run's pipeline");
    assert!(again.listed.load(Ordering::Relaxed), "the start did not queue the listed creation");
    assert!(variant.listed.load(Ordering::Relaxed), "the start did not queue the listed creation's variant");
    assert_eq!(variant.kind_now(), KIND_QUAD_LISTED);
    settled(&[again.clone(), variant.clone()], |p| p.made.get().is_some(), "made");
    let after = blobs::totals();
    if deleted {
        assert_eq!(after[0], before[0], "pipelines the start made with a blob, with every entry deleted");
        assert_eq!(after[1] - before[1], 2, "pipelines the start compiled: the listed creation and its variant");
    }
    let before = counts();
    let masked_again = drawn_with(&variant);
    let asked = counts();
    assert_eq!(asked[1] - before[1], 1, "the variant's first ask found it made");
    assert_eq!(asked[2..], before[2..], "the variant's ask waited, or made it");
    assert_eq!(blobs::totals()[..2], after[..2], "a pipeline was made at the variant's draw");
    assert_eq!(masked_again, masked_first, "the variant the start made is not the one its first draw made");

    say_asks();
    blobs::end();
    let _ = std::fs::remove_dir_all(&dir);
}
