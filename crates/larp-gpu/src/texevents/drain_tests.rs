//! A drain's reads of the uploads the texture thread has not reached
//! ([`read_at_drain`]), by the drain's thread alone and with the drain
//! readers: on the layer's host device, from memory of the test's.

use super::*;

/// A title description of a 2D texture with every level, in the console's
/// own tiling (`crate::resource::ResourceDesc` as words).
fn described(size: u32, format: u32) -> [u32; 14] {
    const TEXTURE_2D: u32 = 3;
    let levels = size.ilog2() + 1;
    let mut words = [0; 14];
    words[0] = TEXTURE_2D;
    words[4] = size;
    words[6] = size;
    words[7] = 1 | levels << 16;
    words[8] = format;
    words[9] = 1;
    words
}

/// A texture's memory as the title would hold it: bytes of its own.
fn memory(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

/// A burst of placements the texture thread has reached none of, drained
/// with `readers` threads: every upload must hold its own texture's levels
/// as [`crate::texture::detile_into`] lays them out.
fn drained_burst(textures: &[(Arc<Shape>, Vec<u8>)], readers: usize) {
    for (shape, tiled) in textures {
        let hosted = Arc::new(Hosted::make(shape, NEW).expect("a host description of the texture"));
        hosted.queued.fetch_add(1, Relaxed);
        // (Detiled by the CPU: what goes up tiled for the card is
        // `card_tests`'.)
        let late = Arc::new(Late { card: false, ..Arc::into_inner(Late::new(hosted, shape.clone(), tiled.as_ptr() as u64)).unwrap() });
        with_queue(|q| q.uploads.push(Pending { late, frame: 0 }));
    }
    let drained = take_reading(readers).expect("the burst's uploads");
    assert_eq!(drained.uploads.len(), textures.len());
    // In the queue's order, whoever read them.
    for (n, (upload, (shape, tiled))) in drained.uploads.iter().zip(textures).enumerate() {
        let (buffer, offset, from) = upload.from.as_ref().unwrap_or_else(|| panic!("upload {n} has no bytes"));
        assert!(Arc::ptr_eq(from, shape), "upload {n} is another texture's");
        let f = shape.footprints(&upload.hosted.desc).expect("the footprints of its levels");
        let mut data = std::ptr::null_mut();
        // SAFETY: upload memory, mapped for as long as the buffer lives;
        // `f.total` bytes from the cut's offset are the upload's.
        let got = unsafe {
            buffer.Map(0, None, Some(&mut data)).expect("map the upload memory");
            std::slice::from_raw_parts(data.cast::<u8>().add(*offset as usize), f.total as usize)
        };
        // The same bytes with the levels detiled over them here: equal
        // only if the read had put every byte of every level there.
        let mut expected = got.to_vec();
        assert!(crate::texture::detile_into(&shape.layout, tiled, expected.as_mut_ptr(), &f.parts));
        assert!(expected == got, "upload {n} ({readers} readers) does not hold its texture's levels");
        // SAFETY: the mapping above.
        unsafe { buffer.Unmap(0, None) };
    }
}

#[test]
#[ignore = "requires the layer's host device (D3D12 with enhanced barriers)"]
fn a_burst_of_unread_uploads_is_drained_the_same_by_one_reader_and_by_several() {
    const RGBA8: u32 = 28;
    const BC3: u32 = 77;
    // (On a machine without a GPU: the software adapter of `LARP_WARP_DLL`.)
    let _ = crate::host::test_adapter();
    larp_core::logging::init();
    crate::host::host().expect("the layer's host device");
    // More than a frame's worth for one thread: 48 textures with their
    // levels, one of them over what a drain shares with its readers.
    let mut sizes: Vec<(u32, u32)> = (0..47).map(|n| ([64, 128, 256, 512][n % 4], [RGBA8, BC3][n % 2])).collect();
    sizes.push((2048, RGBA8));
    let textures: Vec<(Arc<Shape>, Vec<u8>)> = sizes
        .iter()
        .enumerate()
        .map(|(n, &(size, format))| {
            let shape = shape(&described(size, format), 0, false).expect("the console layout of the texture");
            let tiled = memory(n as u64 + 1, shape.size);
            (shape, tiled)
        })
        .collect();
    assert!(textures.last().unwrap().0.size > SHARED_MOST);
    let read = |n: usize| DRAIN_READS[n].load(Relaxed);

    // As before: the drain's thread reads every one. (Twice: the first
    // burst also makes the upload memory and the textures' heaps, and the
    // lines' times are set side by side.)
    for _ in 0..2 {
        let before = [read(0), read(1), read(5)];
        drained_burst(&textures, 1);
        assert_eq!([read(0), read(1), read(5)], [before[0] + 1, before[1] + 48, before[2]]);
        drain_line();
    }

    // With the drain readers: the same uploads, some of them read by the
    // readers (which of them depends on when each thread wakes: a burst
    // the readers got none of is tried again).
    let before = read(5);
    for _ in 0..50 {
        drained_burst(&textures, 4);
        if read(5) != before {
            break;
        }
    }
    assert!(read(5) > before, "the drain readers read none of 50 bursts");
    drain_line();
    assert_eq!(parse_drain_readers(Some("1"), 32), 1);
    assert_eq!(parse_drain_readers(Some("64"), 32), 8);
    assert_eq!(parse_drain_readers(Some("0"), 32), 1);
    assert_eq!(parse_drain_readers(None, 32), 4);
    assert_eq!(parse_drain_readers(None, 8), 2);
    assert_eq!(parse_drain_readers(None, 2), 1);
}
