//! Console programs in assembly (`llvm-mc -triple=amdgcn -mcpu=gfx1030`),
//! each with the container it sits in: what one instruction in a fixed
//! frame does not reach.

use super::container::*;

pub struct Program {
    pub name: &'static str,
    pub shape: Shape,
    pub source: &'static str,
}

/// A compute program of 64 threads with four root constants in `s0..s3`
/// and a table's address in `s4`: its first view a raw buffer the program
/// writes.
fn compute() -> Shape {
    Shape::compute(8, 5 << 1, [8, 8, 1]).constants(4, 0, 0).param(TABLE, 4, 1).used(UAV, TABLE, 0, 4, 4, 1)
}

pub fn all() -> Vec<Program> {
    let mut list = Vec::new();
    let mut add = |name, shape, source| list.push(Program { name, shape, source });
    // `larp-gpu`'s `kept_tests`: a position and nothing else.
    add(
        "vertex: a constant position",
        Shape::vertex(2).position(),
        "
        v_mov_b32 v0, 0
        v_mov_b32 v1, 1.0
        exp pos0 v0, v0, v0, v1 done
        s_endpgm
        ",
    );
    add(
        "vertex: an attribute, the vertex and instance numbers, two outputs",
        Shape::vertex(12)
            .vertex_input("POSITION", 0, 0, 4, 0x7)
            .vertex_input("TEXCOORD", 0, 1, 7, 0x3)
            .position()
            .vertex_output("TEXCOORD", 0, 1, 0, 0xf)
            .vertex_output("COLOR", 0, 2, 1, 0xf),
        "
        v_cvt_f32_u32 v9, v0
        v_cvt_f32_u32 v10, v3
        v_mov_b32 v11, 1.0
        v_add_f32 v4, v4, v9
        exp pos0 v4, v5, v6, v11 done
        exp param0 v7, v8, v9, v10
        exp param1 v4, v5, v6, v11
        s_endpgm
        ",
    );
    add(
        "compute: a branch the wave takes",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v0, s0
        s_cmp_eq_u32 s1, 0
        s_cbranch_scc1 skip
        v_add_f32 v0, v0, v0
        skip:
        buffer_store_dword v0, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: two arms the wave picks from",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        s_cmp_lt_u32 s1, s2
        s_cbranch_scc0 other
        v_mov_b32 v0, s0
        s_branch join
        other:
        v_mov_b32 v0, s3
        v_mul_f32 v0, v0, v0
        join:
        buffer_store_dword v0, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: a loop the wave counts",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        s_mov_b32 s6, 0
        v_mov_b32 v0, 0
        again:
        v_add_nc_u32 v0, s6, v0
        s_add_u32 s6, s6, 1
        s_cmp_lt_u32 s6, s0
        s_cbranch_scc1 again
        buffer_store_dword v0, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: a branch each lane takes",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v2, s0
        v_cmp_gt_u32 vcc_lo, v0, v1
        s_and_saveexec_b32 s6, vcc_lo
        s_cbranch_execz done
        v_mul_f32 v2, v2, v2
        done:
        s_or_b32 exec_lo, exec_lo, s6
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: two arms each lane picks from",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v2, s0
        v_cmp_gt_u32 vcc_lo, v0, v1
        s_and_saveexec_b32 s6, vcc_lo
        s_xor_b32 s6, exec_lo, s6
        s_cbranch_execz else
        v_mul_f32 v2, v2, v2
        else:
        s_or_saveexec_b32 s6, s6
        s_xor_b32 exec_lo, exec_lo, s6
        s_cbranch_execz done
        v_add_f32 v2, v2, v2
        done:
        s_or_b32 exec_lo, exec_lo, s6
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: a loop each lane leaves on its own",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v2, 0
        s_mov_b32 s6, exec_lo
        again:
        v_add_nc_u32 v2, 1, v2
        v_cmp_lt_u32 vcc_lo, v2, v0
        s_and_b32 exec_lo, exec_lo, vcc_lo
        s_cbranch_execnz again
        s_mov_b32 exec_lo, s6
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: a loop in a branch each lane takes",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v2, 0
        v_cmp_ne_u32 vcc_lo, 0, v1
        s_and_saveexec_b32 s7, vcc_lo
        s_cbranch_execz done
        s_mov_b32 s6, 0
        again:
        v_add_nc_u32 v2, s6, v2
        s_add_u32 s6, s6, 1
        s_cmp_lt_u32 s6, s0
        s_cbranch_scc1 again
        done:
        s_or_b32 exec_lo, exec_lo, s7
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: raw buffer loads and stores of every width",
        compute().used(SRV, TABLE, 8, 4, 4, 1),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        s_load_dwordx4 s[12:15], s[4:5], 0x20
        v_lshlrev_b32 v1, 4, v0
        buffer_load_dword v2, v1, s[12:15], 0 offen
        buffer_load_dwordx2 v[3:4], v1, s[12:15], 0 offen offset:4
        buffer_load_dwordx4 v[4:7], v1, s[12:15], 0 offen offset:16
        v_add_nc_u32 v2, v2, v3
        v_add_nc_u32 v2, v2, v7
        buffer_load_ubyte v3, v1, s[12:15], 0 offen
        buffer_load_sbyte v4, v1, s[12:15], 0 offen offset:1
        buffer_load_ushort v5, v1, s[12:15], 0 offen offset:2
        buffer_load_sshort v6, v1, s[12:15], 0 offen offset:4
        buffer_store_dword v2, v1, s[8:11], 0 offen
        buffer_store_dwordx2 v[3:4], v1, s[8:11], 0 offen offset:4
        buffer_store_dwordx4 v[3:6], v1, s[8:11], 0 offen offset:16
        buffer_store_byte v3, v1, s[8:11], 0 offen offset:32
        buffer_store_short v5, v1, s[8:11], 0 offen offset:34
        s_endpgm
        ",
    );
    add(
        "compute: records of a buffer by index",
        compute().used(SRV, TABLE, 8, 4, 4, 1).stride(16),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        s_load_dwordx4 s[12:15], s[4:5], 0x20
        buffer_load_dword v2, v0, s[12:15], 0 idxen
        buffer_load_dwordx4 v[3:6], v0, s[12:15], 0 idxen
        v_add_nc_u32 v2, v2, v6
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: typed buffer loads and stores",
        compute().used(UAV, TABLE, 8, 4, 4, 1),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        s_load_dwordx4 s[12:15], s[4:5], 0x20
        buffer_load_format_xyzw v[2:5], v0, s[12:15], 0 idxen
        buffer_load_format_x v6, v1, s[12:15], 0 idxen
        v_add_f32 v2, v2, v6
        buffer_store_format_xyzw v[2:5], v0, s[12:15], 0 idxen
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: buffer formats the code converts itself",
        compute().used(SRV, TABLE, 8, 4, 4, 1),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        s_load_dwordx4 s[12:15], s[4:5], 0x20
        tbuffer_load_format_xyzw v[2:5], off, s[12:15], 0 format:[BUF_FMT_8_8_8_8_UNORM]
        tbuffer_load_format_xy v[6:7], off, s[12:15], 0 format:[BUF_FMT_16_16_SNORM] offset:4
        v_add_f32 v2, v2, v6
        tbuffer_load_format_xyzw v[4:7], off, s[12:15], 0 format:[BUF_FMT_2_10_10_10_UNORM] offset:8
        v_add_f32 v2, v2, v7
        tbuffer_load_format_xyzw v[4:7], off, s[12:15], 0 format:[BUF_FMT_8_8_8_8_UINT] offset:12
        v_add_nc_u32 v3, v3, v4
        tbuffer_load_format_xyzw v[4:7], off, s[12:15], 0 format:[BUF_FMT_16_16_16_16_UINT] offset:16
        v_add_nc_u32 v3, v3, v5
        tbuffer_load_format_xyz v[4:6], off, s[12:15], 0 format:[BUF_FMT_32_32_32_FLOAT] offset:24
        v_add_f32 v2, v2, v6
        tbuffer_load_format_xyzw v[4:7], off, s[12:15], 0 format:[BUF_FMT_16_16_16_16_FLOAT] offset:36
        v_add_f32 v2, v2, v4
        tbuffer_load_format_xyzw v[4:7], off, s[12:15], 0 format:[BUF_FMT_8_8_8_8_SNORM] offset:44
        v_add_f32 v2, v2, v4
        tbuffer_load_format_xyzw v[4:7], off, s[12:15], 0 format:[BUF_FMT_16_16_16_16_UNORM] offset:48
        v_add_f32 v2, v2, v4
        tbuffer_load_format_xyz v[4:6], off, s[12:15], 0 format:[BUF_FMT_10_11_11_FLOAT] offset:56
        v_add_f32 v2, v2, v4
        buffer_store_dword v2, off, s[8:11], 0
        buffer_store_dword v3, off, s[8:11], 0 offset:4
        s_endpgm
        ",
    );
    add(
        "compute: buffer atomics",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_lshlrev_b32 v1, 2, v0
        v_mov_b32 v2, s0
        buffer_atomic_add v2, v1, s[8:11], 0 offen glc
        buffer_atomic_umax v2, v1, s[8:11], 0 offen offset:4
        buffer_atomic_umin v2, v1, s[8:11], 0 offen offset:8 glc
        buffer_atomic_smax v2, v1, s[8:11], 0 offen offset:12
        buffer_atomic_smin v2, v1, s[8:11], 0 offen offset:16
        buffer_atomic_and v2, v1, s[8:11], 0 offen offset:20
        buffer_atomic_or v2, v1, s[8:11], 0 offen offset:24 glc
        buffer_atomic_xor v2, v1, s[8:11], 0 offen offset:28
        buffer_atomic_swap v2, v1, s[8:11], 0 offen offset:32 glc
        v_mov_b32 v3, s1
        buffer_atomic_cmpswap v[2:3], v1, s[8:11], 0 offen offset:36 glc
        buffer_store_dword v2, v1, s[8:11], 0 offen offset:64
        s_endpgm
        ",
    );
    // `tests/page_boundaries`: title memory by its address, through the
    // directory of the pages the host copied.
    add(
        "compute: title memory read and written by address",
        Shape::compute(8, 4 << 1, [1, 1, 1]).constants(4, 0, 0),
        "
        v_mov_b32 v0, s0
        v_mov_b32 v1, s1
        global_load_dwordx4 v[4:7], v[0:1], off
        global_load_dword v3, v[0:1], off offset:16
        s_waitcnt vmcnt(0)
        v_add_nc_u32 v4, v4, v3
        v_mov_b32 v2, s2
        v_mov_b32 v3, s3
        global_store_dword v[2:3], v4, off
        global_store_dwordx2 v[2:3], v[5:6], off offset:4
        s_endpgm
        ",
    );
    add(
        "compute: scalars loaded from title memory by address",
        Shape::compute(8, 4 << 1, [1, 1, 1]).constants(4, 0, 0),
        "
        s_load_dwordx8 s[8:15], s[0:1], null
        s_load_dword s6, s[0:1], 0x20
        s_waitcnt lgkmcnt(0)
        v_mov_b32 v0, s2
        v_mov_b32 v1, s3
        v_mov_b32 v4, s8
        v_add_nc_u32 v4, s15, v4
        v_add_nc_u32 v4, s6, v4
        global_store_dword v[0:1], v4, off
        s_endpgm
        ",
    );
    add(
        "compute: lanes outside a branch leave title memory alone",
        Shape::compute(8, 4 << 1, [8, 1, 1]).constants(4, 0, 0),
        "
        v_mov_b32 v2, s0
        v_mov_b32 v3, s1
        v_mov_b32 v4, 0
        s_mov_b32 s4, exec_lo
        v_cmpx_eq_u32 0, v0
        global_load_dword v4, v[2:3], off
        s_waitcnt vmcnt(0)
        global_store_dword v[2:3], v4, off offset:4
        s_mov_b32 exec_lo, s4
        s_endpgm
        ",
    );
    add(
        "compute: constants of a table and of a root descriptor, a buffer at another",
        Shape::compute(8, 6 << 1, [8, 8, 1])
            .param(TABLE, 0, 0)
            .root_descriptor(2, 1)
            .root_descriptor(4, 2)
            .used(UAV, TABLE, 0, 4, 0, 0)
            .used(CBV, TABLE, 8, 4, 0, 0)
            .used(CBV, DESCRIPTOR, 0, 4, 2, 1)
            .used(SRV, DESCRIPTOR, 0, 4, 4, 2),
        "
        s_mov_b32 s1, 0
        s_load_dwordx4 s[8:11], s[0:1], null
        s_load_dwordx4 s[20:23], s[0:1], 0x20
        s_buffer_load_dwordx4 s[12:15], s[20:23], 0x10
        s_mov_b32 s16, s2
        s_or_b32 s17, s3, 0x10000
        s_mov_b32 s18, -1
        s_mov_b32 s19, 0x20007fac
        s_buffer_load_dword s6, s[16:19], 0x40
        s_buffer_load_dwordx2 s[24:25], s[16:19], s12
        s_waitcnt lgkmcnt(0)
        v_mov_b32 v2, s12
        v_add_f32 v2, s15, v2
        v_add_f32 v2, s6, v2
        v_add_f32 v2, s25, v2
        s_mov_b32 s16, s4
        s_or_b32 s17, s5, 0x10000
        v_lshlrev_b32 v1, 4, v0
        tbuffer_load_format_xyzw v[3:6], v1, s[16:19], 0 format:[BUF_FMT_32_32_32_32_FLOAT] offen
        v_add_f32 v2, v2, v3
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: group memory between barriers",
        Shape::compute(8, 5 << 1 | 1 << 15, [8, 8, 1]).constants(4, 0, 0).param(TABLE, 4, 1).used(UAV, TABLE, 0, 4, 4, 1),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mul_lo_u32 v2, 8, v1
        v_add_nc_u32 v2, v2, v0
        v_lshlrev_b32 v2, 2, v2
        v_mov_b32 v3, s0
        ds_write_b32 v2, v3
        s_waitcnt lgkmcnt(0)
        s_barrier
        v_xor_b32 v4, 4, v2
        ds_read_b32 v5, v4
        ds_read_u8 v6, v4 offset:1
        ds_read_u16 v7, v4 offset:2
        s_waitcnt lgkmcnt(0)
        v_add_nc_u32 v5, v5, v6
        v_add_nc_u32 v5, v5, v7
        ds_add_rtn_u32 v6, v2, v5
        ds_write_b8 v2, v5 offset:128
        ds_write_b16 v2, v5 offset:130
        s_waitcnt lgkmcnt(0)
        buffer_store_dword v6, v2, s[8:11], 0 offen
        s_endpgm
        ",
    );
    add(
        "compute: the thread's and the group's numbers",
        Shape::compute(8, 5 << 1 | 7 << 7 | 2 << 11, [4, 4, 2]).constants(4, 0, 0).param(TABLE, 4, 1).used(UAV, TABLE, 0, 4, 4, 1),
        "
        s_mov_b32 s9, s5
        s_mov_b32 s5, 0
        s_load_dwordx4 s[12:15], s[4:5], null
        v_add_nc_u32 v3, v0, v1
        v_add_nc_u32 v3, v3, v2
        v_add_nc_u32 v3, s9, v3
        v_add_nc_u32 v3, s6, v3
        v_add_nc_u32 v3, s7, v3
        buffer_store_dword v3, off, s[12:15], 0
        s_endpgm
        ",
    );
    add(
        "compute: images sampled, read, measured and written",
        Shape::compute(20, 6 << 1, [8, 8, 1])
            .constants(4, 0, 0)
            .param(TABLE, 4, 1)
            .param(TABLE, 5, 2)
            .used(UAV, TABLE, 0, 8, 4, 1)
            .used(SRV, TABLE, 8, 8, 4, 1)
            .used(SRV, TABLE, 16, 8, 4, 1)
            .used(UAV, TABLE, 24, 8, 4, 1)
            .used(SAMPLER, TABLE, 0, 4, 5, 2),
        "
        s_mov_b32 s6, s5
        s_mov_b32 s5, 0
        s_mov_b32 s7, 0
        s_load_dwordx8 s[8:15], s[4:5], null
        s_load_dwordx8 s[16:23], s[4:5], 0x20
        s_load_dwordx8 s[24:31], s[4:5], 0x40
        s_load_dwordx8 s[32:39], s[4:5], 0x60
        s_load_dwordx4 s[40:43], s[6:7], null
        v_cvt_f32_u32 v2, v0
        v_cvt_f32_u32 v3, v1
        v_mov_b32 v4, 0
        image_sample_lz v[5:8], v[2:3], s[16:23], s[40:43] dmask:0xf dim:SQ_RSRC_IMG_2D
        image_sample_l v[9:10], v[2:4], s[16:23], s[40:43] dmask:0x3 dim:SQ_RSRC_IMG_2D
        v_add_f32 v5, v5, v9
        image_gather4_lz v[8:11], v[2:3], s[16:23], s[40:43] dmask:0x1 dim:SQ_RSRC_IMG_2D
        v_add_f32 v5, v5, v8
        image_load v[8:11], [v0, v1], s[16:23] dmask:0xf dim:SQ_RSRC_IMG_2D unorm
        v_add_f32 v5, v5, v11
        image_load_mip v[8:11], [v0, v1, v4], s[16:23] dmask:0xf dim:SQ_RSRC_IMG_2D unorm
        v_add_f32 v5, v5, v10
        image_load v[8:11], [v0, v1, v4], s[24:31] dmask:0xf dim:SQ_RSRC_IMG_3D unorm
        v_add_f32 v5, v5, v8
        image_get_resinfo v[8:11], v4, s[16:23] dmask:0xf dim:SQ_RSRC_IMG_2D
        v_cvt_f32_u32 v8, v8
        v_add_f32 v5, v5, v8
        v_mov_b32 v12, v4
        v_mov_b32 v13, v4
        v_mov_b32 v14, v4
        v_mov_b32 v15, v4
        v_mov_b32 v16, v2
        v_mov_b32 v17, v3
        image_sample_d v[8:11], v[12:17], s[16:23], s[40:43] dmask:0xf dim:SQ_RSRC_IMG_2D
        v_add_f32 v5, v5, v8
        image_sample_c_lz v8, v[15:17], s[16:23], s[40:43] dmask:0x1 dim:SQ_RSRC_IMG_2D
        v_add_f32 v5, v5, v8
        image_store v[5:8], [v0, v1], s[8:15] dmask:0xf dim:SQ_RSRC_IMG_2D unorm
        image_atomic_add v9, [v0, v1], s[32:39] dmask:0x1 dim:SQ_RSRC_IMG_2D unorm glc
        v_mov_b32 v10, v9
        image_atomic_cmpswap v[9:10], [v0, v1], s[32:39] dmask:0x3 dim:SQ_RSRC_IMG_2D unorm glc
        s_endpgm
        ",
    );
    // `buffer_tests`: descriptors the program picks from the heaps by an
    // offset it holds.
    add(
        "compute: views and a sampler picked from the heaps",
        Shape::compute(12, 10 << 1, [8, 8, 1])
            .constants(4, 0, 0)
            .param(TABLE, 4, 1)
            .param(RESOURCE_HEAP, 6, 2)
            .param(SAMPLER_HEAP, 8, 3)
            .used(UAV, TABLE, 0, 4, 4, 1),
        "
        s_mov_b32 s5, 0
        s_mov_b32 s7, 0
        s_mov_b32 s9, 0
        s_load_dwordx4 s[12:15], s[4:5], null
        s_lshl_b32 s10, s0, 5
        s_load_dwordx8 s[16:23], s[6:7], s10
        s_lshl_b32 s10, s1, 5
        s_load_dwordx4 s[24:27], s[6:7], s10
        s_lshl_b32 s10, s2, 4
        s_load_dwordx4 s[28:31], s[8:9], s10
        v_cvt_f32_u32 v2, v0
        v_cvt_f32_u32 v3, v1
        image_sample_lz v[4:7], v[2:3], s[16:23], s[28:31] dmask:0xf dim:SQ_RSRC_IMG_2D
        buffer_load_dword v8, v0, s[24:27], 0 idxen
        v_add_f32 v4, v4, v8
        buffer_store_dword v4, off, s[12:15], 0
        s_endpgm
        ",
    );
    add(
        "compute: a sampler the root signature fixes",
        Shape::compute(12, 5 << 1, [8, 8, 1])
            .constants(4, 0, 0)
            .param(TABLE, 4, 1)
            .used(UAV, TABLE, 0, 4, 4, 1)
            .used(SRV, TABLE, 8, 8, 4, 1),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[12:15], s[4:5], null
        s_load_dwordx8 s[16:23], s[4:5], 0x20
        s_mov_b32 s28, 0x12
        s_mov_b32 s29, 0xfff000
        s_mov_b32 s30, 0x5000000
        s_mov_b32 s31, 0
        v_cvt_f32_u32 v2, v0
        v_cvt_f32_u32 v3, v1
        image_sample_lz v[4:7], v[2:3], s[16:23], s[28:31] dmask:0xf dim:SQ_RSRC_IMG_2D
        buffer_store_dword v4, off, s[12:15], 0
        s_endpgm
        ",
    );
    add(
        "compute: what a wave of 32 knows of its lanes",
        compute(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v2, s0
        v_add_nc_u32 v2, v2, v0
        v_readfirstlane_b32 s6, v2
        v_cmp_gt_u32 vcc_lo, v0, v1
        s_bcnt1_i32_b32 s7, vcc_lo
        s_ff1_i32_b32 s12, vcc_lo
        v_mbcnt_lo_u32_b32 v3, -1, 0
        v_add_nc_u32 v3, s6, v3
        v_add_nc_u32 v3, s7, v3
        v_add_nc_u32 v3, s12, v3
        v_mov_b32_dpp v4, v2 quad_perm:[1,0,3,2] row_mask:0xf bank_mask:0xf
        v_add_nc_u32 v3, v3, v4
        buffer_store_dword v3, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: a group of one wave with branches it takes together",
        Shape::compute(8, 5 << 1, [32, 1, 1]).constants(4, 0, 0).param(TABLE, 4, 1).used(UAV, TABLE, 0, 4, 4, 1),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v2, s0
        v_cmp_gt_u32 vcc_lo, v0, v2
        s_cbranch_vccz none
        v_add_nc_u32 v2, v2, v0
        none:
        v_cmp_lt_u32 vcc_lo, v0, v2
        s_cbranch_vccnz some
        v_add_nc_u32 v2, v2, v2
        some:
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: a wave of 64 that keeps to its halves",
        compute().wave64(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v2, s0
        v_add_nc_u32 v2, v2, v0
        v_cmp_gt_u32 vcc, v0, v1
        s_and_saveexec_b64 s[6:7], vcc
        s_cbranch_execz done
        v_mul_lo_u32 v2, v2, v2
        done:
        s_or_b64 exec, exec, s[6:7]
        v_mov_b32_dpp v4, v2 quad_perm:[1,0,3,2] row_mask:0xf bank_mask:0xf
        v_add_nc_u32 v2, v2, v4
        buffer_store_dword v2, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "compute: a wave of 64 that asks all its lanes",
        compute().wave64(),
        "
        s_mov_b32 s5, 0
        s_load_dwordx4 s[8:11], s[4:5], null
        v_mov_b32 v2, s0
        v_add_nc_u32 v2, v2, v0
        v_readfirstlane_b32 s12, v2
        v_cmp_gt_u32 vcc, v0, v1
        s_bcnt1_i32_b64 s13, vcc
        v_mbcnt_lo_u32_b32 v3, -1, 0
        v_mbcnt_hi_u32_b32 v3, -1, v3
        v_add_nc_u32 v3, s12, v3
        v_add_nc_u32 v3, s13, v3
        buffer_store_dword v3, off, s[8:11], 0
        s_endpgm
        ",
    );
    add(
        "pixel: an attribute to a target",
        Shape::pixel(8, 1 << 1, 0).pixel_input("COLOR", 0, 0, 0, 0xf, false).target(0),
        "
        v_interp_p1_f32 v2, v0, attr0.x
        v_interp_p2_f32 v2, v1, attr0.x
        v_interp_p1_f32 v3, v0, attr0.y
        v_interp_p2_f32 v3, v1, attr0.y
        v_interp_p1_f32 v4, v0, attr0.z
        v_interp_p2_f32 v4, v1, attr0.z
        v_interp_p1_f32 v5, v0, attr0.w
        v_interp_p2_f32 v5, v1, attr0.w
        exp mrt0 v2, v3, v4, v5 done vm
        s_endpgm
        ",
    );
    add(
        "pixel: samples with the quad's derivatives, and pixels it drops",
        Shape::pixel(16, 1 << 1, 0)
            .param(TABLE, 0, 0)
            .param(TABLE, 1, 1)
            .used(SRV, TABLE, 0, 8, 0, 0)
            .used(SAMPLER, TABLE, 0, 4, 1, 1)
            .used(SAMPLER, TABLE, 4, 4, 1, 1)
            .pixel_input("TEXCOORD", 0, 0, 0, 0x3, false)
            .target(0),
        "
        s_mov_b32 s2, s1
        s_mov_b32 s1, 0
        s_mov_b32 s3, 0
        s_load_dwordx8 s[8:15], s[0:1], null
        s_load_dwordx4 s[16:19], s[2:3], null
        s_load_dwordx4 s[20:23], s[2:3], 0x10
        v_interp_p1_f32 v2, v0, attr0.x
        v_interp_p2_f32 v2, v1, attr0.x
        v_interp_p1_f32 v3, v0, attr0.y
        v_interp_p2_f32 v3, v1, attr0.y
        image_sample v[4:7], v[2:3], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D
        v_mov_b32 v8, 0.5
        v_mov_b32 v9, v2
        v_mov_b32 v10, v3
        image_sample_b v[11:14], v[8:10], s[8:15], s[16:19] dmask:0xf dim:SQ_RSRC_IMG_2D
        v_add_f32 v4, v4, v11
        image_sample_c v11, v[8:10], s[8:15], s[20:23] dmask:0x1 dim:SQ_RSRC_IMG_2D
        v_add_f32 v4, v4, v11
        image_get_lod v[11:12], v[2:3], s[8:15], s[16:19] dmask:0x3 dim:SQ_RSRC_IMG_2D
        v_add_f32 v5, v5, v11
        v_cmpx_lt_f32 v7, v8
        exp mrt0 v4, v5, v6, v7 done vm
        s_endpgm
        ",
    );
    add(
        "pixel: a flat attribute, the position, the face and a depth",
        Shape::pixel(16, 1 << 1 | 0xf << 8 | 1 << 12, 1)
            .pixel_input("COLOR", 0, 0, 0, 0xf, true)
            .system_input("SV_Position", 1, 1, 0xf)
            .system_input("SV_IsFrontFace", 9, 2, 0x1)
            .target(0)
            .depth(),
        "
        v_interp_mov_f32 v8, p0, attr0.x
        v_interp_mov_f32 v9, p0, attr0.y
        v_add_f32 v8, v8, v2
        v_add_f32 v9, v9, v3
        v_cmp_gt_f32 vcc_lo, 0, v6
        v_cndmask_b32 v10, v4, v5, vcc_lo
        v_mov_b32_dpp v11, v8 quad_perm:[1,1,3,3] row_mask:0xf bank_mask:0xf
        v_sub_f32 v11, v11, v8
        exp mrt0 v8, v9, v10, v11 vm
        exp mrtz v4, off, off, off done
        s_endpgm
        ",
    );
    list
}
