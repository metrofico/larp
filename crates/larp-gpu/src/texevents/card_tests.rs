//! Uploads detiled on the card (`crate::carddetile`) against the same
//! uploads detiled by the CPU: on the layer's host device, from memory of
//! the test's, through the drain's own list, each host texture read back.

use larp_formats::texture::Dimension;

use super::*;

/// A title description (`crate::resource::ResourceDesc` as words).
fn described(dimension: Dimension, [width, height, depth, levels]: [u32; 4], format: u32, swizzle: u32) -> [u32; 14] {
    let mut words = [0; 14];
    words[0] = match dimension {
        Dimension::Tex1d => 2,
        Dimension::Tex2d => 3,
        Dimension::Tex3d => 4,
    };
    words[4] = width;
    words[6] = height;
    words[7] = depth | levels << 16;
    words[8] = format;
    words[9] = 1;
    // Linear, or the mode by its number.
    words[11] = if swizzle == 0 { 1 } else { 0x100 | swizzle };
    words
}

/// Tiled memory no two words of which are alike.
fn memory(seed: u32, len: usize) -> Vec<u8> {
    (0..len as u32 / 4).flat_map(|i| (i.wrapping_add(seed << 20).wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995).to_le_bytes()).collect()
}

struct Case {
    name: String,
    shape: Arc<Shape>,
    tiled: Vec<u8>,
}

/// A host format of each of `crate::carddetile::ELEMENTS`: R8, R8G8,
/// R8G8B8A8, R16G16B16A16 float, R32G32B32A32 float, BC1, BC3.
const FORMATS: [u32; 7] = [61, 49, 28, 10, 2, 71, 77];

/// Width, height, depth or slices, levels (0: every one) and the first
/// level shown, by dimension, for texels and for 4x4 blocks (whose top
/// level the host wants whole blocks of): one texel, smaller than a block
/// of any mode, sizes of no power of two with every level (the smaller in
/// the mip tail), larger than a 64 KiB block, arrays, a cube's six slices,
/// and a view from a later level on.
fn sizes(dimension: Dimension, block: u32) -> &'static [[u32; 5]] {
    match (dimension, block) {
        (Dimension::Tex1d, _) => &[[77, 1, 1, 0, 0], [1, 1, 1, 1, 0]],
        (Dimension::Tex2d, 1) => &[
            [1, 1, 1, 1, 0],
            [5, 3, 1, 1, 0],
            [37, 19, 1, 0, 0],
            [64, 64, 1, 0, 0],
            [300, 180, 1, 0, 0],
            [16, 16, 3, 0, 0],
            [40, 40, 6, 0, 0],
            [256, 256, 1, 0, 2],
        ],
        (Dimension::Tex2d, _) => &[
            [4, 4, 1, 1, 0],
            [8, 12, 1, 1, 0],
            [36, 20, 1, 0, 0],
            [64, 64, 1, 0, 0],
            [300, 180, 1, 0, 0],
            [16, 16, 3, 0, 0],
            [40, 40, 6, 0, 0],
            [256, 256, 1, 0, 2],
        ],
        (Dimension::Tex3d, 1) => &[[4, 4, 4, 1, 0], [33, 17, 9, 0, 0], [64, 32, 40, 0, 0], [20, 20, 3, 1, 0]],
        (Dimension::Tex3d, _) => &[[4, 4, 4, 1, 0], [32, 16, 9, 0, 0], [64, 32, 40, 0, 0], [20, 20, 3, 1, 0]],
    }
}

/// Every case of one element kind: each dimension and mode of
/// `crate::carddetile::PROVEN` with each of its sizes. The bytes are other
/// ones for each path (`card`): a host texture made where one of the other
/// path's was holds none of its own.
fn cases(element: usize, card: bool) -> Vec<Case> {
    let (bytes, block) = crate::carddetile::ELEMENTS[element];
    let mut cases = Vec::new();
    for (dimension, modes) in crate::carddetile::PROVEN {
        // (No format of blocks has textures of one row.)
        if dimension == Dimension::Tex1d && block != 1 {
            continue;
        }
        for &mode in modes {
            for &[width, height, depth, levels, first] in sizes(dimension, block) {
                let deep = if dimension == Dimension::Tex3d { depth } else { 1 };
                let levels = if levels == 0 { width.max(height).max(deep).ilog2() + 1 } else { levels };
                let name = format!("{dimension:?} mode {mode} {width}x{height}x{depth} levels {levels} from {first}, {bytes} bytes an element of {block}");
                let key = described(dimension, [width, height, depth, levels], FORMATS[element], mode);
                let Some(shape) = shape(&key, first, false) else { panic!("{name}: no console layout") };
                assert_eq!((shape.layout.desc.element_bytes, shape.layout.desc.block, shape.layout.desc.swizzle.0), (bytes, block, mode), "{name}");
                let tiled = memory(cases.len() as u32 + if card { 2049 } else { 1 }, shape.size);
                cases.push(Case { name, shape, tiled });
            }
        }
    }
    cases
}

/// `cases` uploaded in one drain, detiled on the card or by the CPU, and
/// each host texture's uploaded levels read back, at their footprints.
/// None for a case whose host texture the host did not make.
fn uploaded(cases: &[Case], card: bool) -> Vec<Option<Vec<u8>>> {
    let host = crate::host::host().expect("the layer's host device");
    let hosted: Vec<Arc<Hosted>> = cases
        .iter()
        .map(|case| {
            let hosted = Arc::new(Hosted::make(&case.shape, NEW).unwrap_or_else(|| panic!("{}: no host description", case.name)));
            hosted.queued.fetch_add(1, Relaxed);
            let late = Late::new(hosted.clone(), case.shape.clone(), case.tiled.as_ptr() as u64);
            let late = Arc::new(Late { card, ..Arc::into_inner(late).unwrap() });
            with_queue(|q| q.uploads.push(Pending { late, frame: 0 }));
            hosted
        })
        .collect();
    let drained = take_reading(1).expect("the uploads");
    assert_eq!(drained.uploads.len(), cases.len());
    for (upload, case) in drained.uploads.iter().zip(cases) {
        // (One with no host texture has no bytes.)
        if upload.from.is_some() {
            assert_eq!(upload.tiled, card, "{}: detiled {}", case.name, if card { "by the CPU" } else { "on the card" });
            assert_eq!(upload.tiled().is_some(), card, "{}", case.name);
        }
    }
    crate::host::card_test_support::drain(host, drained);
    cases
        .iter()
        .zip(&hosted)
        .map(|(case, hosted)| {
            let texture = hosted.made()?;
            assert!(hosted.ready(), "{}: not drained", case.name);
            let f = case.shape.footprints(&hosted.desc).unwrap_or_else(|| panic!("{}: no footprints", case.name));
            let copies: Vec<_> = f.subresources.iter().copied().zip(f.parts.iter().map(|p| p.footprint)).collect();
            Some(crate::host::card_test_support::read_back(host, texture, hosted.rest(), &copies, f.total))
        })
        .collect()
}

/// Whether `got`, a host texture's levels read back, holds `case`'s
/// levels as [`crate::texture::detile_into`] lays them out: every byte of
/// every row of every subresource (the bytes between rows are no texel's).
fn holds(case: &Case, got: &[u8]) -> Result<(), String> {
    let layout = &case.shape.layout;
    let desc = crate::resource::placed_host_desc(&case.shape.desc).ok_or("no host description")?;
    let f = case.shape.footprints(&desc).ok_or("no footprints")?;
    let mut expected = vec![0u8; f.total as usize];
    if !crate::texture::detile_into(layout, &case.tiled, expected.as_mut_ptr(), &f.parts) {
        return Err("the CPU did not detile it".into());
    }
    for p in &f.parts {
        let m = &layout.mips[p.mip as usize];
        let pitch = p.footprint.Footprint.RowPitch as usize;
        let row = (m.width * layout.desc.element_bytes) as usize;
        for z in 0..m.depth as usize {
            for y in 0..m.height as usize {
                let at = p.footprint.Offset as usize + (z * p.rows as usize + y) * pitch;
                if got[at..at + row] != expected[at..at + row] {
                    return Err(format!("level {} slice {} row {y} of depth {z} differs", p.mip, p.slice));
                }
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires the layer's host device (D3D12 with enhanced barriers)"]
fn uploads_detiled_on_the_card_are_the_ones_the_cpu_detiles() {
    // (On a machine without a GPU: the software adapter of `LARP_WARP_DLL`.)
    let _ = crate::host::test_adapter();
    larp_core::logging::init();
    crate::host::host().expect("the layer's host device");
    assert!(crate::carddetile::most() > 0, "LARP_TEXTURE_DETILE_GPU_MB is 0");
    let (mut compared, mut all, mut wrong) = (0, 0, Vec::new());
    for element in 0..crate::carddetile::ELEMENTS.len() {
        // By the CPU too: the path that was there, through the same drain
        // and read back.
        for card in [false, true] {
            let cases = cases(element, card);
            all += cases.len();
            let by = if card { "the card" } else { "the CPU" };
            for (case, got) in cases.iter().zip(uploaded(&cases, card)) {
                // A texture the host does not make has no upload on either
                // path; the layouts whose every texture is such are not
                // proven by this test.
                let Some(got) = got else {
                    wrong.push(format!("{}: the host made no texture ({by})", case.name));
                    continue;
                };
                match holds(case, &got) {
                    Ok(()) => compared += 1,
                    Err(e) => wrong.push(format!("{} detiled by {by}: {e}", case.name)),
                }
            }
        }
        crate::carddetile::line();
    }
    drain_line();
    assert!(wrong.is_empty(), "{} of {all} uploads are wrong:\n{}", wrong.len(), wrong.join("\n"));
    // Seven modes of rows and of textures and three of volumes for each
    // kind of texel, seven of textures and three of volumes for each of
    // block: 82 and 68 cases, on both paths.
    assert_eq!((compared, all), (1092, 1092));

    // The measure of the test itself: a dispatch with two of its constants
    // exchanged (words 14 and 15, where the bits of x and of y inside a
    // block go) must leave a texture that is not the CPU's.
    const R8G8B8A8: u32 = 28;
    const SW_4KB_S: u32 = 5;
    let key = described(Dimension::Tex2d, [64, 64, 1, 1], R8G8B8A8, SW_4KB_S);
    let shape = Arc::new(make_shape(&key, 0, false).expect("the console layout"));
    let desc = crate::resource::placed_host_desc(&shape.desc).expect("a host description");
    let f = shape.footprints(&desc).expect("the footprints");
    let mut passes = crate::carddetile::passes(&shape.layout, R8G8B8A8, &f.parts).ok().expect("the dispatches");
    for pass in &mut passes {
        pass.words.swap(14, 15);
    }
    assert!(shape.card.set(Ok(passes)).is_ok());
    let tiled = memory(4097, shape.size);
    let case = [Case { name: "exchanged constants".into(), shape, tiled }];
    let got = uploaded(&case, true).remove(0).expect("a host texture");
    assert!(holds(&case[0], &got).is_err(), "a wrong dispatch left the CPU's texture: the test compares nothing");
}
