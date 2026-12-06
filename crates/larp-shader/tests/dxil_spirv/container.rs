//! Console shader containers around machine code, by the layouts of
//! `native.rs`: what the title passes at pipeline creation, built here
//! since no game file may be read.

fn put32(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn put64(bytes: &mut [u8], at: usize, value: u64) {
    bytes[at..at + 8].copy_from_slice(&value.to_le_bytes());
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Vertex,
    Pixel,
    Compute,
}

/// Root parameter types as the root layout table numbers them.
pub const CONSTANTS: u32 = 0;
pub const DESCRIPTOR: u32 = 1;
pub const TABLE: u32 = 3;
pub const RESOURCE_HEAP: u32 = 5;
pub const SAMPLER_HEAP: u32 = 6;

/// Resource types of the used-resource table.
pub const SRV: u8 = 0;
pub const SAMPLER: u8 = 1;
pub const CBV: u8 = 2;
pub const UAV: u8 = 3;

/// A row of a signature part: the semantic's name and index, the system
/// value (0 none, 1 position), the component type (3 float, 1 unsigned),
/// the register and the channel mask.
#[derive(Clone)]
pub struct Row {
    pub name: &'static str,
    pub index: u32,
    pub system: u32,
    pub component: u32,
    pub register: u32,
    pub mask: u8,
}

/// Everything of a container but its code.
#[derive(Clone)]
pub struct Shape {
    pub stage: Stage,
    pub wave64: bool,
    pub vgprs: u16,
    /// Root layout entries: type, table offset in dwords, user SGPRs, base
    /// register, first user-data dword, root slot.
    pub layout: Vec<(u32, u32, u32, u32, u8, u8)>,
    /// Used resources: type, root type, table offset in dwords, lower
    /// bound, stride, descriptor dwords, first user-data dword, root slot.
    pub used: Vec<(u8, u32, u32, u32, u32, u8, u8, u8)>,
    /// The stage data after the record, to where the code may start.
    pub stage_data: Vec<u8>,
    pub lds_bytes: u32,
    pub inputs: Vec<Row>,
    pub outputs: Vec<Row>,
}

const RECORD: usize = 0x68;
const STAGE_DATA: usize = RECORD + 0x54;

impl Shape {
    fn new(stage: Stage, vgprs: u16, stage_data: usize) -> Self {
        Shape {
            stage,
            wave64: false,
            vgprs,
            layout: Vec::new(),
            used: Vec::new(),
            stage_data: vec![0; stage_data],
            lds_bytes: 0,
            inputs: Vec::new(),
            outputs: Vec::new(),
        }
    }

    /// A vertex program with no inputs and no outputs yet.
    pub fn vertex(vgprs: u16) -> Self {
        Self::new(Stage::Vertex, vgprs, 0x18c)
    }

    /// A compute program: `user_sgprs` user SGPRs (`COMPUTE_PGM_RSRC2`
    /// bits 1-5), the thread-group size.
    pub fn compute(vgprs: u16, rsrc2: u32, threads: [u32; 3]) -> Self {
        let mut s = Self::new(Stage::Compute, vgprs, 0x34);
        put32(&mut s.stage_data, 0x24, rsrc2);
        for (axis, size) in threads.into_iter().enumerate() {
            put32(&mut s.stage_data, 0x28 + 4 * axis, size);
        }
        s
    }

    /// A pixel program: `SPI_PS_INPUT_ADDR`, `DB_SHADER_CONTROL`, no export
    /// patches.
    pub fn pixel(vgprs: u16, input_addr: u32, db_shader_control: u32) -> Self {
        const PATCHES: usize = 0x14c;
        const PATCH_BYTES: usize = 4 + 10 * 10 * 4;
        let mut s = Self::new(Stage::Pixel, vgprs, PATCHES + 8 * PATCH_BYTES);
        put32(&mut s.stage_data, 0x134, input_addr);
        put32(&mut s.stage_data, 0x138, db_shader_control);
        for mrt in 0..8 {
            put32(&mut s.stage_data, PATCHES + mrt * PATCH_BYTES, u32::MAX);
        }
        s
    }

    pub fn wave64(mut self) -> Self {
        self.wave64 = true;
        self
    }

    /// Root constants in `sgprs` user SGPRs from user-data dword
    /// `user_data`, root slot `slot`.
    pub fn constants(mut self, sgprs: u32, user_data: u8, slot: u8) -> Self {
        self.layout.push((CONSTANTS, 0, sgprs, 0, user_data, slot));
        self
    }

    /// A root parameter of one user SGPR (a table's address, a heap's).
    pub fn param(mut self, root: u32, user_data: u8, slot: u8) -> Self {
        self.layout.push((root, 0, 1, 0, user_data, slot));
        self
    }

    /// A root descriptor: a 64-bit address in two user SGPRs.
    pub fn root_descriptor(mut self, user_data: u8, slot: u8) -> Self {
        self.layout.push((DESCRIPTOR, 0, 2, 0, user_data, slot));
        self
    }

    /// A descriptor the program reads from a table (or root descriptor).
    pub fn used(mut self, kind: u8, root: u32, table_offset_dwords: u32, dwords: u8, user_data: u8, slot: u8) -> Self {
        self.used.push((kind, root, table_offset_dwords, 0, 0, dwords, user_data, slot));
        self
    }

    /// The record size of the descriptor [`Self::used`] named last.
    pub fn stride(mut self, bytes: u32) -> Self {
        self.used.last_mut().expect("a used resource").4 = bytes;
        self
    }

    /// The position as output register 0.
    pub fn position(mut self) -> Self {
        self.outputs.push(Row { name: "SV_Position", index: 0, system: 1, component: 3, register: 0, mask: 0xf });
        self
    }

    /// A vertex attribute the fetch shader leaves in `vgpr` and after:
    /// signature register `row`.
    pub fn vertex_input(mut self, name: &'static str, index: u32, row: u8, vgpr: u8, mask: u8) -> Self {
        const INPUTS: usize = 0x24;
        const COUNT: usize = 0xc4;
        let n = u32::from_le_bytes(self.stage_data[COUNT..COUNT + 4].try_into().unwrap()) as usize;
        let at = INPUTS + 5 * n;
        // usage (generic), row, channel mask, VGPR of channel 0, highest channel
        self.stage_data[at..at + 5].copy_from_slice(&[6, row, mask, vgpr, 3]);
        put32(&mut self.stage_data, COUNT, n as u32 + 1);
        self.inputs.push(Row { name, index, system: 0, component: 3, register: row.into(), mask });
        self
    }

    /// A vertex output `exp param<param>` writes: signature register `row`.
    pub fn vertex_output(mut self, name: &'static str, index: u32, row: u8, param: u8, mask: u8) -> Self {
        const OUTPUTS: usize = 0xc8;
        const COUNT: usize = 0x188;
        let n = u32::from_le_bytes(self.stage_data[COUNT..COUNT + 4].try_into().unwrap()) as usize;
        let at = OUTPUTS + 6 * n;
        // usage (generic), row, parameter, row again, slot, flags
        self.stage_data[at..at + 6].copy_from_slice(&[6, row, param, row, 0, 0]);
        put32(&mut self.stage_data, COUNT, n as u32 + 1);
        self.outputs.push(Row { name, index, system: 0, component: 3, register: row.into(), mask });
        self
    }

    /// A pixel input `v_interp` of attribute `attr` reads: signature
    /// register `row`.
    pub fn pixel_input(mut self, name: &'static str, index: u32, row: u8, attr: u8, mask: u8, flat: bool) -> Self {
        const INPUTS: usize = 0x24;
        const COUNT: usize = 0x124;
        let n = u32::from_le_bytes(self.stage_data[COUNT..COUNT + 4].try_into().unwrap()) as usize;
        let at = INPUTS + 8 * n;
        self.stage_data[at..at + 8].copy_from_slice(&[6, row, mask, attr, 0, 0, 0, flat.into()]);
        put32(&mut self.stage_data, COUNT, n as u32 + 1);
        self.inputs.push(Row { name, index, system: 0, component: 3, register: row.into(), mask });
        self
    }

    /// A render target as output register `n`.
    pub fn target(mut self, n: u32) -> Self {
        self.outputs.push(Row { name: "SV_Target", index: n, system: 64, component: 3, register: n, mask: 0xf });
        self
    }

    /// A system value among the inputs: the position (1) or the front
    /// face (9), in signature register `row`.
    pub fn system_input(mut self, name: &'static str, system: u32, row: u32, mask: u8) -> Self {
        let component = if system == 9 { 1 } else { 3 };
        self.inputs.push(Row { name, index: 0, system, component, register: row, mask });
        self
    }

    /// The depth as an output with no register.
    pub fn depth(mut self) -> Self {
        self.outputs.push(Row { name: "SV_Depth", index: 0, system: 65, component: 3, register: u32::MAX, mask: 1 });
        self
    }

    /// The container with `code` as the stage's program.
    pub fn container(&self, code: &[u32]) -> Vec<u8> {
        let layout_at = STAGE_DATA + self.stage_data.len();
        let used_at = layout_at + 20 * self.layout.len();
        let code_at = used_at + 20 * self.used.len();
        let mut payload = vec![0; code_at];
        put64(&mut payload, 0, 6);
        let slot = match self.stage {
            Stage::Vertex => 0x28,
            Stage::Pixel => 0x30,
            Stage::Compute => 0x60,
        };
        for other in [0x08, 0x10, 0x18, 0x20, 0x28, 0x30, 0x48, 0x60] {
            put64(&mut payload, other, if other == slot { RECORD as u64 } else { 0xDEAD_BEEF_DEAD_BEEF });
        }
        put64(&mut payload, RECORD, code_at as u64);
        put64(&mut payload, RECORD + 8, (code.len() * 4) as u64);
        put32(&mut payload, RECORD + 0x14, if self.wave64 { 0 } else { 1 << 5 });
        put64(&mut payload, RECORD + 0x28, layout_at as u64);
        put64(&mut payload, RECORD + 0x30, used_at as u64);
        put32(&mut payload, RECORD + 0x38, self.layout.len() as u32);
        put32(&mut payload, RECORD + 0x3c, self.used.len() as u32);
        put32(&mut payload, RECORD + 0x4c, self.lds_bytes);
        put32(&mut payload, RECORD + 0x50, self.vgprs.into());
        payload[STAGE_DATA..layout_at].copy_from_slice(&self.stage_data);
        for (i, &(root, offset, sgprs, register, user_data, slot)) in self.layout.iter().enumerate() {
            let at = layout_at + 20 * i;
            put32(&mut payload, at, root);
            put32(&mut payload, at + 4, offset);
            put32(&mut payload, at + 8, sgprs);
            put32(&mut payload, at + 12, register);
            payload[at + 16] = user_data;
            payload[at + 17] = slot;
        }
        for (i, &(kind, root, offset, lower, stride, dwords, user_data, slot)) in self.used.iter().enumerate() {
            let at = used_at + 20 * i;
            payload[at] = kind;
            payload[at + 1] = root as u8;
            put32(&mut payload, at + 4, offset);
            put32(&mut payload, at + 8, lower);
            put32(&mut payload, at + 12, stride);
            payload[at + 16] = dwords;
            payload[at + 17] = user_data;
            payload[at + 18] = slot;
        }
        payload.extend(code.iter().flat_map(|word| word.to_le_bytes()));

        let mut fssm = b"FSSM".to_vec();
        fssm.extend(0x101_u32.to_le_bytes());
        fssm.extend((payload.len() as u64).to_le_bytes());
        fssm.extend(payload);
        let mut compressed = vec![0; zlib_rs::compress_bound(fssm.len())];
        let (packed, status) = zlib_rs::compress_slice(&mut compressed, &fssm, Default::default());
        assert_eq!(status, zlib_rs::ReturnCode::Ok);

        // The DXIL part's data: the program header, the XDAT index of one
        // native blob, the blob.
        let mut program = vec![0; 48];
        let kind = match self.stage {
            Stage::Pixel => 0,
            Stage::Vertex => 1,
            Stage::Compute => 5,
        };
        put32(&mut program, 0, kind << 16 | 0x66);
        program[8..12].copy_from_slice(b"DXIL");
        put32(&mut program, 12, 0x106);
        program[24..28].copy_from_slice(b"XDAT");
        put32(&mut program, 28, 1);
        put32(&mut program, 32, 0x24);
        put32(&mut program, 36, 0x0d);
        put32(&mut program, 40, 48);
        put32(&mut program, 44, (24 + packed.len()) as u32);
        program.extend(b"XBCH");
        program.extend(3_u32.to_le_bytes());
        program.extend((packed.len() as u64).to_le_bytes());
        program.extend((fssm.len() as u64).to_le_bytes());
        program.extend_from_slice(packed);
        program.resize(program.len().next_multiple_of(4), 0);
        let dwords = (program.len() / 4) as u32;
        put32(&mut program, 4, dwords);

        let mut parts: Vec<(&[u8; 4], Vec<u8>)> = Vec::new();
        for (fourcc, rows) in [(b"ISG1", &self.inputs), (b"OSG1", &self.outputs)] {
            if !rows.is_empty() {
                parts.push((fourcc, signature(rows)));
            }
        }
        parts.push((b"DXIL", program));
        let mut container = vec![0; 32 + 4 * parts.len()];
        container[..4].copy_from_slice(b"DXBC");
        put32(&mut container, 20, 1);
        put32(&mut container, 28, parts.len() as u32);
        for (i, (fourcc, data)) in parts.iter().enumerate() {
            let at = container.len();
            put32(&mut container, 32 + 4 * i, at as u32);
            container.extend(*fourcc);
            container.extend((data.len() as u32).to_le_bytes());
            container.extend(data);
        }
        let size = container.len() as u32;
        put32(&mut container, 24, size);
        container
    }
}

/// A signature part (`ISG1`, `OSG1`, `PSG1`): 32 bytes a row, then the
/// names.
fn signature(rows: &[Row]) -> Vec<u8> {
    let mut part = vec![0; 8 + 32 * rows.len()];
    put32(&mut part, 0, rows.len() as u32);
    put32(&mut part, 4, 8);
    for (i, row) in rows.iter().enumerate() {
        let at = 8 + 32 * i;
        let name = part.len() as u32;
        put32(&mut part, at + 4, name);
        put32(&mut part, at + 8, row.index);
        put32(&mut part, at + 12, row.system);
        put32(&mut part, at + 16, row.component);
        put32(&mut part, at + 20, row.register);
        part[at + 24] = row.mask;
        part.extend(row.name.as_bytes());
        part.push(0);
    }
    part.resize(part.len().next_multiple_of(4), 0);
    part
}
