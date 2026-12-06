//! Texture uploads detiled on the card.
//!
//! The title's texture bytes lie in the console's tiled layout. An upload
//! of `crate::texevents` read them into a buffer of its thread's and
//! detiled them from there into upload memory (`crate::texture::detile_into`):
//! two passes of the CPU over every byte, the second a gather, on the
//! texture thread or, for what that thread had not reached, on the
//! submission's (`Doing::TextureRead` in the hitch lines). Here the CPU
//! copies the bytes once, as the title holds them, into upload memory, and
//! the card detiles them: one compute dispatch per subresource
//! (`larp_formats::texture::card`, the shader and its constants) writes
//! the linear rows into a buffer on the card, laid out as the host's
//! footprints, and the drain's copies into the texture take that buffer
//! for their source in place of the upload memory.
//!
//! Through a buffer, not into the texture: a block-compressed texture
//! takes no unordered access, and a texture made for it would no longer be
//! the texture the CPU path makes. `CopyTextureRegion` from a buffer is
//! what the drain did already.
//!
//! **Which uploads.** Those whose layout the test of this module's path
//! compares with the CPU's on the host device ([`PROVEN`], [`ELEMENTS`];
//! `crate::texevents` `card_tests`), while the rows waiting for one drain
//! fit [`most`]. Every other upload is detiled by the CPU as before, and
//! counted by why ([`Why`]).
//!
//! **Order.** The dispatches are recorded in the drain's list ahead of its
//! copies ([`Staging::detile`]), so the list is what it was with the rows'
//! source exchanged: uploads before the textures' move to the shader-read
//! state, in the events' order.
//!
//! **Memory.** The rows' buffer ([`Staging`]) is the drain's until its
//! submission has finished (`crate::host::retire`), then kept for a later
//! drain: at most [`most`] bytes of them are kept, the smallest let go
//! first. The pipeline is made once, by the first read that needs it.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};

use larp_formats::texture::card::{Pass, SOURCE, WORDS};
use larp_formats::texture::{Dimension, Layout};
use windows::Win32::Graphics::Direct3D12::*;
use windows::core::s;

use crate::host::{host, transition};

/// The swizzle modes by dimension whose detiling on the card the host
/// device test compares with the CPU's (`larp_formats::texture::Swizzle`
/// numbers: linear, and the `S` and `D` modes of 256-byte, 4 KiB and
/// 64 KiB blocks; a volume's `S` modes are the thick ones). The modes the
/// CPU copies do not handle (pipe and bank XOR, several samples) have no
/// dispatch either. Not covered, for want of a host texture to compare:
/// rows of one texel's height in a block-compressed format.
pub(crate) const PROVEN: [(Dimension, &[u32]); 3] =
    [(Dimension::Tex1d, &[0, 1, 2, 5, 6, 9, 10]), (Dimension::Tex2d, &[0, 1, 2, 5, 6, 9, 10]), (Dimension::Tex3d, &[0, 5, 9])];

/// The elements the test covers: bytes, and texels per side (4: a block of
/// a block-compressed format).
pub(crate) const ELEMENTS: [(u32, u32); 7] = [(1, 1), (2, 1), (4, 1), (8, 1), (16, 1), (8, 4), (16, 4)];

/// Whether a texture laid out as `layout` is one of those the test covers.
fn proven(layout: &Layout) -> bool {
    let d = &layout.desc;
    d.samples == 1
        && (d.dimension != Dimension::Tex1d || d.block == 1)
        && ELEMENTS.contains(&(d.element_bytes, d.block))
        && PROVEN.iter().any(|(dimension, modes)| *dimension == d.dimension && modes.contains(&d.swizzle.0))
}

/// The most bytes of rows that wait for one drain to be detiled on the
/// card, and the most the kept buffers hold: `LARP_TEXTURE_DETILE_GPU_MB`
/// (0, and without the variable: every upload is detiled by the CPU, as
/// before). Off unless asked for: the first session with the title on the
/// card's detiling (RTX 5070 Ti, 2026-12-06) showed lighting in blocks that
/// the CPU's build before did not. The replacement of the cascades' shadow
/// program was skipped in that build too (`crate::shader_replace`,
/// `LARP_NVIDIA_SHADOW_REPLACE`), which is the likelier cause; this stays
/// off until a session with it on has shown the picture right.
pub(crate) fn most() -> u64 {
    static MOST: OnceLock<u64> = OnceLock::new();
    *MOST.get_or_init(|| parse_most(std::env::var("LARP_TEXTURE_DETILE_GPU_MB").ok().as_deref()))
}

fn parse_most(raw: Option<&str>) -> u64 {
    match raw.map(str::trim) {
        None => 0,
        Some(off) if off.eq_ignore_ascii_case("off") => 0,
        Some(n) => n.parse::<u64>().map_or(128, |n| n.min(2048)) << 20,
    }
}

/// Why an upload was detiled by the CPU with the switch on.
#[derive(Clone, Copy)]
pub(crate) enum Why {
    /// Its layout or format is not one the test covers.
    NotProven = 0,
    /// The layout has no dispatch (an offset past the shader's 32 bits).
    NoPass = 1,
    /// The rows waiting for the drain would pass [`most`].
    Bound = 2,
    /// The pipeline could not be made.
    NoPipeline = 3,
}

/// Since the start: uploads the card detiled, their bytes as the title
/// holds them, their dispatches; uploads left to the CPU by [`Why`]; the
/// bytes of the rows of all of those; uploads that went without a copy
/// because no buffer for their rows could be had.
static CARD: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
static LEFT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static LEFT_BYTES: AtomicU64 = AtomicU64::new(0);
static NO_ROWS: AtomicU64 = AtomicU64::new(0);

/// An upload of `bytes` of rows was left to the CPU.
pub(crate) fn left(why: Why, bytes: u64) {
    LEFT[why as usize].fetch_add(1, Relaxed);
    LEFT_BYTES.fetch_add(bytes, Relaxed);
}

/// The dispatches that detile the subresources `parts` of a texture laid
/// out as `layout`, of DXGI format `format`, into rows at the parts'
/// footprints; or why it has none.
pub(crate) fn passes(layout: &Layout, format: u32, parts: &[crate::texture::Part]) -> Result<Vec<Pass>, Why> {
    // (A format with a stencil plane has two layouts; the uploads carry
    // the first.)
    if !proven(layout) || larp_formats::texture::format(format).is_none_or(|f| f.stencil) {
        return Err(Why::NotProven);
    }
    parts
        .iter()
        .map(|p| {
            let f = &p.footprint.Footprint;
            let depth_pitch = f.RowPitch.checked_mul(p.rows).ok_or(Why::NoPass)?;
            layout.card_pass(p.mip, p.slice, p.footprint.Offset, f.RowPitch, depth_pitch).map_err(|_| Why::NoPass)
        })
        .collect()
}

struct Work {
    root: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
}
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Work {}
// SAFETY: as above.
unsafe impl Sync for Work {}

/// The pass, made at the first ask (by a thread that reads uploads); none
/// if the shader or the pipeline could not be made, said once.
fn work() -> Option<&'static Work> {
    static WORK: OnceLock<Option<Work>> = OnceLock::new();
    WORK.get_or_init(|| match make() {
        Ok(work) => Some(work),
        Err(e) => {
            tracing::warn!(error = %e, "texture events: no pass to detile on the card; the CPU detiles every upload");
            None
        }
    })
    .as_ref()
}

/// Whether the pass is there; if not, the upload of `bytes` of rows that
/// asked is counted as left to the CPU.
pub(crate) fn ready(bytes: u64) -> bool {
    let ready = work().is_some();
    if !ready {
        left(Why::NoPipeline, bytes);
    }
    ready
}

/// Constants b0 ([`WORDS`] of them), the tiled bytes at t0, the rows at u0.
fn make() -> windows::core::Result<Work> {
    let device = &host().ok_or_else(windows::core::Error::empty)?.device;
    let code = crate::host::compile(SOURCE, s!("main"), s!("cs_5_1"))?;
    let root = crate::host::root_signature_from_params(
        device,
        &[
            crate::host::root_param_constants(0, WORDS as u32),
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_SRV, 0),
            crate::host::root_param_descriptor(D3D12_ROOT_PARAMETER_TYPE_UAV, 0),
        ],
    )?;
    // SAFETY: the root signature and the code live through the call.
    let pipeline = unsafe {
        device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
            ..Default::default()
        })?
    };
    crate::host::name(&pipeline, || "texture events' detiling on the card".into());
    Ok(Work { root, pipeline })
}

/// An upload of a drain whose bytes went up as the title holds them.
pub(crate) struct Tiled<'a> {
    /// Where the card reads them (upload memory).
    pub(crate) address: u64,
    /// Their bytes.
    pub(crate) size: u64,
    /// The bytes of the rows they are detiled into.
    pub(crate) rows: u64,
    pub(crate) passes: &'a [Pass],
}

/// A buffer on the card for rows, in the common state between lists.
struct Rows(ID3D12Resource, u64);
// SAFETY: D3D12 resources are free-threaded.
unsafe impl Send for Rows {}

/// The rows' buffers no drain holds.
static KEPT: Mutex<Vec<Rows>> = Mutex::new(Vec::new());

/// The rows of a drain's tiled uploads: a buffer on the card and where in
/// it each upload's rows start. Dropped once the drain's submission has
/// finished (`crate::host::retire`): the buffer is kept for a later drain.
pub(crate) struct Staging {
    rows: Option<Rows>,
    /// By upload of the drain; none for one that is not tiled.
    at: Vec<Option<u64>>,
}

impl Staging {
    /// For the uploads of a drain (`None`: not a tiled one). None if none
    /// is tiled, or if no buffer could be had: the tiled uploads then go
    /// without a copy, as an upload does that got no upload memory
    /// (counted; said once).
    pub(crate) fn new(uploads: &[Option<Tiled>]) -> Option<Staging> {
        let mut len = 0u64;
        let at: Vec<Option<u64>> = uploads
            .iter()
            .map(|u| {
                let u = u.as_ref()?;
                let at = len;
                len += u.rows.next_multiple_of(512);
                Some(at)
            })
            .collect();
        if len == 0 {
            return None;
        }
        let kept = {
            let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            let fits = kept.iter().enumerate().filter(|(_, r)| r.1 >= len).min_by_key(|(_, r)| r.1).map(|(i, _)| i);
            fits.map(|i| kept.swap_remove(i))
        };
        let rows = kept.or_else(|| {
            let size = len.next_multiple_of(4 << 20);
            let buffer = host()?.uav_buffer(crate::hostmem::Pool::Upload, size)?;
            crate::host::name(&buffer, || "texture events' rows detiled on the card".into());
            Some(Rows(buffer, size))
        });
        if rows.is_none() {
            let tiled = uploads.iter().flatten().count() as u64;
            if NO_ROWS.fetch_add(tiled, Relaxed) == 0 {
                tracing::warn!(
                    "texture events: no buffer on the card for {len} bytes of rows; {tiled} uploads go without their \
                     copy (said once; counted)"
                );
            }
            return None;
        }
        Some(Staging { rows, at })
    }

    /// The buffer and the offset in it of the rows of the drain's upload
    /// `n`, if that is a tiled one.
    pub(crate) fn rows(&self, n: usize) -> Option<(&ID3D12Resource, u64)> {
        Some((&self.rows.as_ref()?.0, (*self.at.get(n)?)?))
    }

    /// Records the dispatches of `uploads` (those [`Staging::new`] was
    /// given) into `list`, and leaves the buffer a copy source.
    ///
    /// # Safety
    /// An open list; the uploads' memory and this live until it has run.
    pub(crate) unsafe fn detile(&self, list: &ID3D12GraphicsCommandList, uploads: &[Option<Tiled>]) {
        let (Some(Rows(buffer, _)), Some(work)) = (&self.rows, work()) else { return };
        // SAFETY: the caller's; our root signature and pipeline. Every
        // dispatch reads inside its upload's bytes and writes inside its
        // rows (`Layout::card_pass`).
        unsafe {
            list.ResourceBarrier(&[transition(buffer, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            list.SetComputeRootSignature(&work.root);
            list.SetPipelineState(&work.pipeline);
            let rows = buffer.GetGPUVirtualAddress();
            for (u, at) in uploads.iter().zip(&self.at) {
                let (Some(u), Some(at)) = (u, at) else { continue };
                list.SetComputeRootShaderResourceView(1, u.address);
                list.SetComputeRootUnorderedAccessView(2, rows + at);
                for pass in u.passes {
                    list.SetComputeRoot32BitConstants(0, WORDS as u32, pass.words.as_ptr().cast(), 0);
                    list.Dispatch(pass.groups[0], pass.groups[1], pass.groups[2]);
                }
                for (n, add) in [1, u.size, u.passes.len() as u64].into_iter().enumerate() {
                    CARD[n].fetch_add(add, Relaxed);
                }
            }
            list.ResourceBarrier(&[transition(buffer, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        }
    }

    /// After the list's copies out of the buffer: back to the state it is
    /// kept in.
    ///
    /// # Safety
    /// The open list [`Staging::detile`] recorded into.
    pub(crate) unsafe fn copied(&self, list: &ID3D12GraphicsCommandList) {
        let Some(Rows(buffer, _)) = &self.rows else { return };
        // SAFETY: the caller's.
        unsafe { list.ResourceBarrier(&[transition(buffer, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COMMON)]) };
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        let Some(rows) = self.rows.take() else { return };
        let mut gone = Vec::new();
        {
            let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
            kept.push(rows);
            // The largest serve every drain: the smallest go first.
            kept.sort_unstable_by_key(|r| std::cmp::Reverse(r.1));
            while kept.iter().map(|r| r.1).sum::<u64>() > most() {
                gone.extend(kept.pop());
            }
        }
        // (Released with no lock held.)
        drop(gone);
    }
}

/// The run's line of the uploads detiled on the card and of those left to
/// the CPU, said with the drains' ([`crate::texevents::drain_line`]) if it
/// changed: the last such line of a log is the run's. Two runs of the same
/// scene with `LARP_TEXTURE_DETILE_GPU_MB` at 0 and not are compared by
/// the `TextureRead` seconds of the hitch lines, the drains' line and the
/// times between presents.
pub(crate) fn line() {
    static SAID: AtomicU64 = AtomicU64::new(0);
    let left = |why: Why| LEFT[why as usize].load(Relaxed);
    let all_left: u64 = LEFT.iter().map(|n| n.load(Relaxed)).sum();
    let card = |n: usize| CARD[n].load(Relaxed);
    let now = card(0) + all_left + NO_ROWS.load(Relaxed);
    if SAID.swap(now, Relaxed) == now {
        return;
    }
    tracing::info!(
        "texture events: the card detiled {} uploads ({} MB as the title holds them) in {} dispatches; with the switch on the CPU \
         detiled {} others ({} MB of rows): {} of a layout or format not proven, {} with no dispatch, {} past \
         the {} MB of rows a drain may hold, {} with no pipeline; {} went without a copy for want of a buffer for \
         their rows (expected 0) (LARP_TEXTURE_DETILE_GPU_MB {})",
        card(0),
        card(1) >> 20,
        card(2),
        all_left,
        LEFT_BYTES.load(Relaxed) >> 20,
        left(Why::NotProven),
        left(Why::NoPass),
        left(Why::Bound),
        most() >> 20,
        left(Why::NoPipeline),
        NO_ROWS.load(Relaxed),
        most() >> 20,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use larp_formats::texture::{Desc, Swizzle};

    #[test]
    fn what_the_test_does_not_cover_is_the_cpus() {
        const R8G8B8A8: u32 = 28;
        const D24_S8: u32 = 45;
        let layout = |dimension, block, samples, swizzle| {
            let (height, element_bytes) = (if dimension == Dimension::Tex1d { 1 } else { 16 }, 4 * block);
            Layout::new(&Desc { dimension, width: 16, height, depth: 1, mips: 1, element_bytes, block, samples, swizzle }).unwrap()
        };
        let covered = layout(Dimension::Tex2d, 1, 1, Swizzle::SW_4KB_S);
        assert!(passes(&covered, R8G8B8A8, &[]).is_ok());
        // A stencil plane, several samples, pipe XOR, a row of blocks.
        assert!(matches!(passes(&covered, D24_S8, &[]), Err(Why::NotProven)));
        assert!(matches!(passes(&layout(Dimension::Tex2d, 1, 4, Swizzle::SW_4KB_S), R8G8B8A8, &[]), Err(Why::NotProven)));
        assert!(matches!(passes(&layout(Dimension::Tex2d, 1, 1, Swizzle::SW_64KB_R_X), R8G8B8A8, &[]), Err(Why::NotProven)));
        assert!(matches!(passes(&layout(Dimension::Tex1d, 4, 1, Swizzle::LINEAR), R8G8B8A8, &[]), Err(Why::NotProven)));
    }

    #[test]
    fn the_switch() {
        assert_eq!(parse_most(None), 0);
        assert_eq!(parse_most(Some("0")), 0);
        assert_eq!(parse_most(Some(" 64 ")), 64 << 20);
        assert_eq!(parse_most(Some("off")), 0);
        assert_eq!(parse_most(Some("on")), 128 << 20);
        assert_eq!(parse_most(Some("999999")), 2048 << 20);
    }
}
