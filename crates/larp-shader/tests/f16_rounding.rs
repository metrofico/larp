//! The two ways the translator rounds an f32 result to a 16-bit float on
//! its bits (`emit/lower.rs`: `f16_bits`, and `f16_bits_short` under pass
//! 512 of `LARP_SHADER_OPT`), written out here as arithmetic on a `u32`
//! and compared for every f32 there is, in both rounding modes. The
//! shorter one may replace the longer only because of this: the same bits
//! for zeros of both signs, denormals of both widths, ties, overflows,
//! infinities and every NaN.
//!
//! These are transcriptions of what the lowering emits, instruction for
//! instruction; that the emitted code is the transcription is what
//! `spirv_run.rs` runs (the programs of the 16-bit opcodes, both ways, on
//! a Vulkan device).

/// `f16_bits`: a normal half and a denormal half each computed, and one
/// chosen.
fn long(x: u32, rtz: bool) -> u32 {
    let sign = (x >> 16) & 0x8000;
    let a = x & 0x7fff_ffff;
    let rebased = a.wrapping_sub(0x3800_0000);
    let normal = if rtz {
        rebased >> 13
    } else {
        let lsb = (rebased >> 13) & 1;
        rebased.wrapping_add(0xfff).wrapping_add(lsb) >> 13
    };
    let big = if rtz { 0x7bff } else { 0x7c00 };
    let normal = if normal >= 0x7c00 { big } else { normal };
    let normal = if a == 0x7f80_0000 { 0x7c00 } else { normal };
    // (The lowering computes the denormal half for every value and takes it
    // for these alone: for the others its shifts are by amounts that give
    // nothing defined.)
    let r = if a < 0x3880_0000 {
        let e = a >> 23;
        let s = (126 - e).min(31);
        let mant = if e == 0 { 0 } else { (a & 0x7f_ffff) | 0x80_0000 };
        let q = mant >> s;
        if rtz {
            q
        } else {
            let s1 = s - 1;
            let half = (mant >> s1) & 1;
            let below = (1u32 << s1) - 1;
            let rest = u32::from(mant & below != 0);
            let lsb = q & 1;
            q + (half & (rest | lsb))
        }
    } else {
        normal
    };
    let r = if a > 0x7f80_0000 { ((a >> 13) & 0x3ff) | 0x7e00 } else { r };
    r | sign
}

/// `f16_bits_short`: one shift of the mantissa, by the half's kind.
fn short(x: u32, rtz: bool) -> u32 {
    let sign = (x >> 16) & 0x8000;
    let a = x & 0x7fff_ffff;
    let e = a >> 23;
    let mant = (a & 0x7f_ffff) | 0x80_0000;
    // (signed maximum, unsigned minimum: `dx.op.binary` 37 and 40)
    let s = ((126u32.wrapping_sub(e) as i32).max(13) as u32).min(31);
    let base = ((e.wrapping_sub(113) as i32).max(0) as u32) << 10;
    let q = mant >> s;
    let r = if rtz {
        let r = (q + base).min(0x7bff);
        if a == 0x7f80_0000 { 0x7c00 } else { r }
    } else {
        let lsb = q & 1;
        let half = 0x7fff_ffffu32 >> (32 - s);
        (((mant + half + lsb) >> s) + base).min(0x7c00)
    };
    let r = if a > 0x7f80_0000 { ((a >> 13) & 0x3ff) | 0x7e00 } else { r };
    r | sign
}

fn alike(values: impl Iterator<Item = u32>) {
    for x in values {
        for rtz in [false, true] {
            assert_eq!(long(x, rtz), short(x, rtz), "f32 {x:#010x}, toward zero: {rtz}");
        }
    }
}

/// Every exponent with the mantissas around a tie, a carry and the ends,
/// both signs.
#[test]
fn both_roundings_give_the_same_half_around_every_edge() {
    let mantissas = (0..23).flat_map(|bit| {
        let b = 1u32 << bit;
        [b - 1, b, b + 1, b | b >> 1, (b | b >> 1) + 1, 0x7f_ffff ^ b, 0x7f_ffff - (b - 1)]
    });
    let mantissas: Vec<u32> = mantissas.chain([0, 0x7f_ffff]).map(|m| m & 0x7f_ffff).collect();
    alike((0..=255u32).flat_map(|e| mantissas.iter().map(move |m| e << 23 | m)).flat_map(|a| [a, a | 0x8000_0000]));
}

/// The claim itself. About a minute in a release build.
#[test]
#[ignore = "every f32, twice: `cargo test --release -p larp-shader --test f16_rounding -- --ignored`"]
fn both_roundings_give_the_same_half_for_every_f32() {
    alike(0..=u32::MAX);
}
