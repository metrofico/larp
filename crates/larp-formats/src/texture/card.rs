//! Detiling on the card: what [`Layout::detile`] does on the CPU, as the
//! constants of one compute dispatch per subresource ([`Pass`]) and the
//! shader that runs it ([`SOURCE`]).
//!
//! Detiling moves whole elements: each element of the linear rows comes
//! from one address of the tiled memory, which [`Layout::offset`] gives.
//! The shader holds that function; [`Pass::element`] and [`Pass::word`] are
//! the same function in Rust, compared here with [`Layout::offset`] and
//! with [`Layout::detile`] byte for byte, for every mode the CPU copies
//! handle. What the shader itself writes is compared with
//! [`Layout::detile`] where it runs (`larp-gpu`, on its host device).

use super::{Dimension, Error, Layout, Swizzle};

/// The shader: `main`, a compute shader with threads of 8x8x1, [`Pass`]'s
/// words as constants at b0, the tiled memory as 32-bit words at t0 and
/// the linear rows as words at u0.
pub const SOURCE: &str = include_str!("card.hlsl");

/// The 32-bit constants of a [`Pass`].
pub const WORDS: usize = 17;

/// The threads of a group along x and y (one along z).
const GROUP: u32 = 8;

/// One subresource's detiling as a dispatch of [`SOURCE`]: its constants,
/// in the order of the shader's `Constants`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pass {
    pub words: [u32; WORDS],
    /// The groups to dispatch.
    pub groups: [u32; 3],
}

const SRC: usize = 0;
const SLICE_BYTES: usize = 1;
const DST: usize = 2;
const ROW_WORDS: usize = 3;
const SLICE_WORDS: usize = 4;
const WIDTH: usize = 5;
const HEIGHT: usize = 6;
const ELEMENT_LOG2: usize = 7;
const IS_TILED: usize = 8;
const PITCH: usize = 9;
const BLOCK_LOG2: usize = 10;
const BLOCK_LOGS: usize = 11;
const TAIL_X: usize = 12;
const TAIL_Y: usize = 13;
const X_BITS: usize = 14;

/// The bit of the byte offset each bit of a coordinate inside a block
/// becomes, a nibble each, from an axis' table of offsets ([`Layout`]'s
/// `pattern`); and log2 of the table's length. `None`: not a power of two
/// of at most 8 bits, or a bit past 15.
fn bits(table: &[u32]) -> Option<(u32, u32)> {
    let count = table.len().trailing_zeros();
    if !table.len().is_power_of_two() || count > 8 {
        return None;
    }
    let mut packed = 0;
    for i in 0..count {
        let to = table[1 << i];
        if !to.is_power_of_two() || to.trailing_zeros() > 15 {
            return None;
        }
        packed |= to.trailing_zeros() << (4 * i);
    }
    Some((packed, count))
}

impl Layout {
    /// The dispatch that detiles mip `mip` of array slice `slice` (3D:
    /// every depth slice of the mip, `slice` 0) as [`Layout::detile`]
    /// does, into rows `row_pitch` bytes apart and depth slices
    /// `depth_pitch` apart that start `at` bytes into the rows' buffer.
    /// The three must be multiples of 4.
    ///
    /// `Unsupported` where the copies do not work ([`Layout::addressable`])
    /// and where an offset does not fit the shader's 32 bits.
    pub fn card_pass(&self, mip: u32, slice: u32, at: u64, row_pitch: u32, depth_pitch: u32) -> Result<Pass, Error> {
        let m = self.mips.get(mip as usize).ok_or(Error::Invalid)?;
        let three_d = self.desc.dimension == Dimension::Tex3d;
        if (three_d && slice != 0) || slice >= self.slices {
            return Err(Error::Invalid);
        }
        let n = self.desc.element_bytes;
        if !at.is_multiple_of(4) || !row_pitch.is_multiple_of(4) || !depth_pitch.is_multiple_of(4) || row_pitch < m.width * n {
            return Err(Error::Invalid);
        }
        if !self.addressable() {
            return Err(Error::Unsupported);
        }
        let fits = |v: u64| u32::try_from(v).map_err(|_| Error::Unsupported);
        // Every offset the shader forms is below one of these two.
        fits(self.size)?;
        let end = at
            + u64::from(m.depth - 1) * u64::from(depth_pitch)
            + u64::from(m.height - 1) * u64::from(row_pitch)
            + u64::from(m.width * n).next_multiple_of(4);
        fits(end)?;
        let mut words = [0; WORDS];
        words[SRC] = fits(u64::from(slice) * self.slice_size + m.offset)?;
        words[SLICE_BYTES] = fits(self.slice_size)?;
        words[DST] = fits(at / 4)?;
        words[ROW_WORDS] = row_pitch / 4;
        words[SLICE_WORDS] = depth_pitch / 4;
        words[WIDTH] = m.width;
        words[HEIGHT] = m.height;
        words[ELEMENT_LOG2] = n.trailing_zeros();
        if self.desc.swizzle == Swizzle::LINEAR {
            words[PITCH] = m.pitch;
        } else {
            let mut logs = [0; 3];
            for axis in 0..3 {
                let (packed, count) = bits(&self.pattern[axis]).ok_or(Error::Unsupported)?;
                if self.block[axis] != 1 << count {
                    return Err(Error::Unsupported);
                }
                words[X_BITS + axis] = packed;
                logs[axis] = count;
            }
            words[IS_TILED] = 1;
            words[PITCH] = m.pitch / self.block[0];
            words[BLOCK_LOG2] = self.alignment.trailing_zeros();
            words[BLOCK_LOGS] = logs[0] | logs[1] << 8 | logs[2] << 16;
            if let Some(tail) = m.tail {
                words[TAIL_X] = tail.x;
                words[TAIL_Y] = tail.y;
            }
        }
        let row_words = (m.width * n).div_ceil(4);
        Ok(Pass { words, groups: [row_words.div_ceil(GROUP), m.height.div_ceil(GROUP), m.depth] })
    }
}

impl Pass {
    /// The shader's `spread`.
    fn spread(c: u32, bits: u32) -> u32 {
        (0..8).fold(0, |at, i| at | ((c >> i) & 1) << ((bits >> (4 * i)) & 15))
    }

    /// The shader's `element`: the byte offset in the tiled memory of
    /// element (`x`, `y`) of depth or array slice `z`.
    pub fn element(&self, x: u32, y: u32, z: u32) -> u32 {
        let w = &self.words;
        let logs = [w[BLOCK_LOGS] & 255, (w[BLOCK_LOGS] >> 8) & 255, (w[BLOCK_LOGS] >> 16) & 255];
        let base = w[SRC] + (z >> logs[2]) * w[SLICE_BYTES];
        if w[IS_TILED] == 0 {
            return base + ((y * w[PITCH] + x) << w[ELEMENT_LOG2]);
        }
        let (x, y) = (x + w[TAIL_X], y + w[TAIL_Y]);
        let inside = |c: u32, axis: usize| Pass::spread(c & ((1 << logs[axis]) - 1), w[X_BITS + axis]);
        let blocks = (y >> logs[1]) * w[PITCH] + (x >> logs[0]);
        base + (blocks << w[BLOCK_LOG2]) + (inside(y, 1) | inside(z, 2)) + inside(x, 0)
    }

    /// The shader's `main` for the thread `id`: the word of the rows'
    /// buffer it writes and its value, read from `tiled`. `None`: it
    /// writes nothing.
    pub fn word(&self, tiled: &[u8], id: [u32; 3]) -> Option<(u32, u32)> {
        let w = &self.words;
        let read = |word: u32| {
            let at = word as usize * 4;
            u32::from_le_bytes([tiled[at], tiled[at + 1], tiled[at + 2], tiled[at + 3]])
        };
        if id[1] >= w[HEIGHT] {
            return None;
        }
        let mut value = 0;
        if w[ELEMENT_LOG2] >= 2 {
            let words_log2 = w[ELEMENT_LOG2] - 2;
            let e = id[0] >> words_log2;
            if e >= w[WIDTH] {
                return None;
            }
            value = read((self.element(e, id[1], id[2]) >> 2) + (id[0] & ((1 << words_log2) - 1)));
        } else {
            let per = 4 >> w[ELEMENT_LOG2];
            let first = id[0] * per;
            if first >= w[WIDTH] {
                return None;
            }
            let bits = 8 << w[ELEMENT_LOG2];
            let mask = (1 << bits) - 1;
            for i in 0..4 {
                if i < per && first + i < w[WIDTH] {
                    let at = self.element(first + i, id[1], id[2]);
                    value |= ((read(at >> 2) >> ((at & 3) * 8)) & mask) << (i * bits);
                }
            }
        }
        Some((w[DST] + id[2] * w[SLICE_WORDS] + id[1] * w[ROW_WORDS] + id[0], value))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Desc;
    use super::*;

    /// Tiled memory no two words of which are alike.
    fn memory(len: usize) -> Vec<u8> {
        (0..len as u32 / 4).flat_map(|i| (i.wrapping_mul(0x9e37_79b9) ^ 0x5bd1_e995).to_le_bytes()).collect()
    }

    /// Every thread of `pass`'s dispatch, run into `rows`.
    fn dispatch(pass: &Pass, tiled: &[u8], rows: &mut [u8]) {
        let [gx, gy, gz] = pass.groups;
        for z in 0..gz {
            for y in 0..gy * GROUP {
                for x in 0..gx * GROUP {
                    if let Some((at, value)) = pass.word(tiled, [x, y, z]) {
                        rows[at as usize * 4..][..4].copy_from_slice(&value.to_le_bytes());
                    }
                }
            }
        }
    }

    /// Every subresource of `desc` detiled by the dispatch's function and
    /// by [`Layout::detile`]; how many were compared.
    fn compare(desc: &Desc) -> u32 {
        let layout = Layout::new(desc).unwrap_or_else(|e| panic!("{desc:?}: {e:?}"));
        assert!(layout.addressable(), "{desc:?}");
        let tiled = memory(layout.size as usize);
        let three_d = desc.dimension == Dimension::Tex3d;
        let slices = if three_d { 1 } else { desc.depth };
        let mut compared = 0;
        for mip in 0..desc.mips {
            let m = layout.mips[mip as usize];
            for slice in 0..slices {
                // As a host footprint lays rows out, at an offset.
                let row_pitch = (m.width * desc.element_bytes).next_multiple_of(256);
                let depth_pitch = row_pitch * m.height;
                let at = 512;
                let len = at + (depth_pitch * m.depth) as usize;
                let pass = layout.card_pass(mip, slice, at as u64, row_pitch, depth_pitch).unwrap_or_else(|e| panic!("{desc:?}: {e:?}"));
                for z in 0..m.depth {
                    for (x, y) in [(0, 0), (m.width - 1, m.height - 1), (m.width / 2, m.height / 3)] {
                        let z = if three_d { z } else { slice };
                        let element = pass.element(x, y, if three_d { z } else { 0 });
                        assert_eq!(u64::from(element), layout.offset(mip, x, y, z).unwrap(), "{desc:?} mip {mip} ({x}, {y}, {z})");
                    }
                }
                let mut by_pass = vec![0u8; len];
                dispatch(&pass, &tiled, &mut by_pass);
                let mut by_cpu = vec![0u8; len];
                layout.detile(&tiled, mip, slice, &mut by_cpu[at..], row_pitch as usize, depth_pitch as usize).unwrap();
                assert!(by_pass == by_cpu, "{desc:?} mip {mip} slice {slice}: the dispatch's rows are not the CPU's");
                compared += 1;
            }
        }
        compared
    }

    #[test]
    fn the_dispatch_is_the_cpu_detile_for_every_mode_the_copies_handle() {
        let thin = [
            Swizzle::LINEAR,
            Swizzle::SW_256B_S,
            Swizzle::SW_256B_D,
            Swizzle::SW_4KB_S,
            Swizzle::SW_4KB_D,
            Swizzle::SW_64KB_S,
            Swizzle::SW_64KB_D,
        ];
        // Texels of 1 to 16 bytes, and blocks of 8 and 16.
        let elements = [(1, 1), (2, 1), (4, 1), (8, 1), (16, 1), (8, 4), (16, 4)];
        let mut compared = 0;
        for (element_bytes, block) in elements {
            let full = |w: u32, h: u32, d: u32| 32 - w.max(h).max(d).leading_zeros();
            for swizzle in thin {
                // Sizes of a power of two and not, smaller than a block and
                // larger, alone and with every level; arrays and a cube.
                for (width, height, depth, mips) in
                    [(1, 1, 1, 1), (5, 3, 1, 1), (37, 19, 1, 0), (64, 64, 1, 0), (300, 180, 1, 0), (16, 16, 3, 0), (40, 40, 6, 0), (128, 20, 2, 1)]
                {
                    let mips = if mips == 0 { full(width, height, 1) } else { mips };
                    let desc = Desc { dimension: Dimension::Tex2d, width, height, depth, mips, element_bytes, block, samples: 1, swizzle };
                    compared += compare(&desc);
                }
            }
            // One row.
            for swizzle in thin {
                let desc = Desc { dimension: Dimension::Tex1d, width: 77, height: 1, depth: 1, mips: 7, element_bytes, block, samples: 1, swizzle };
                compared += compare(&desc);
            }
            // Volumes: linear, and the thick layouts.
            for swizzle in [Swizzle::LINEAR, Swizzle::SW_4KB_S, Swizzle::SW_64KB_S] {
                for (width, height, depth, mips) in [(4, 4, 4, 1), (33, 17, 9, 0), (64, 32, 40, 0), (20, 20, 3, 1)] {
                    let mips = if mips == 0 { full(width, height, depth) } else { mips };
                    let desc = Desc { dimension: Dimension::Tex3d, width, height, depth, mips, element_bytes, block, samples: 1, swizzle };
                    compared += compare(&desc);
                }
            }
        }
        assert!(compared > 3000, "{compared}");
    }

    #[test]
    fn what_the_copies_do_not_handle_has_no_dispatch() {
        let desc = |swizzle, samples| Desc {
            dimension: Dimension::Tex2d,
            width: 64,
            height: 64,
            depth: 1,
            mips: 1,
            element_bytes: 4,
            block: 1,
            samples,
            swizzle,
        };
        for (swizzle, samples) in [(Swizzle::SW_64KB_R_X, 1), (Swizzle::SW_64KB_Z_X, 1), (Swizzle::SW_64KB_S_T, 1), (Swizzle::SW_64KB_S, 4)] {
            let layout = Layout::new(&desc(swizzle, samples)).unwrap();
            assert_eq!(layout.card_pass(0, 0, 0, 256, 256 * 64), Err(Error::Unsupported));
        }
        let layout = Layout::new(&desc(Swizzle::SW_4KB_S, 1)).unwrap();
        assert_eq!(layout.card_pass(1, 0, 0, 256, 256 * 64), Err(Error::Invalid));
        assert_eq!(layout.card_pass(0, 1, 0, 256, 256 * 64), Err(Error::Invalid));
        assert_eq!(layout.card_pass(0, 0, 2, 256, 256 * 64), Err(Error::Invalid));
        assert_eq!(layout.card_pass(0, 0, 0, 252, 256 * 64), Err(Error::Invalid));
    }
}
