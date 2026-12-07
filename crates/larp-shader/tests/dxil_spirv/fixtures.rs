//! The console programs made here and the converter's command line: what
//! `dxil_spirv.rs` converts and `examples/shader_cost.rs` counts.

use std::path::Path;
use std::process::{Command, Stdio};

use larp_shader::HwStage;
use larp_shader::emit::{self, HostShader};

pub const S_ENDPGM: u32 = 0xBF81_0000;

/// The root signature `larp-gpu` makes for a translated shader
/// (`pipeline/host.rs`), as the converter's options: the user data is root
/// constants; a root view is a root descriptor, but the title's root UAVs
/// and the lists of table slots, which are tables of one view (and so, to
/// the converter, views in the heap like any other).
pub fn bindings(shader: &HostShader) -> Vec<String> {
    let mut args = Vec::new();
    let mut root = |kind: &str, slot: u8| {
        args.extend(["--root-descriptor".to_owned(), kind.to_owned(), emit::ROOT_CBV_SPACE.to_string(), slot.to_string()]);
    };
    for &slot in &shader.root_cbvs {
        root("cbv", slot);
    }
    for &slot in shader.root_srvs.iter().filter(|&&s| s != emit::SLOT_TABLES) {
        root("srv", slot);
    }
    for &slot in &shader.root_uavs {
        if slot == emit::SLOT_FAULTS || slot == emit::sites::SLOT_RT_COUNTS {
            root("uav", slot);
        }
    }
    let dwords = shader.user_data_dwords();
    if dwords > 0 {
        args.extend(["--root-constant".to_owned(), emit::USER_DATA_SPACE.to_string(), "0".to_owned(), "0".to_owned(), dwords.to_string()]);
    }
    args
}

/// `source` assembled for the console's GPU generation.
pub fn assemble(folder: &Path, name: &str, wave64: bool, source: &str) -> Vec<u32> {
    let object = folder.join(format!("{name}.o"));
    let binary = folder.join(format!("{name}.bin"));
    // (the wave's size is how the lane masks are spelled: `vcc_lo` or `vcc`)
    let lanes = if wave64 { "-mattr=+wavefrontsize64" } else { "-mattr=+wavefrontsize32,-wavefrontsize64" };
    let mut child = Command::new("llvm-mc")
        .args(["-triple=amdgcn", "-mcpu=gfx1030", lanes, "-filetype=obj", "-o"])
        .arg(&object)
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("llvm-mc on PATH");
    {
        use std::io::Write as _;
        let mut stdin = child.stdin.take().expect("piped stdin");
        stdin.write_all(b".text\n").and_then(|()| stdin.write_all(source.as_bytes())).expect("llvm-mc reads its input");
    }
    let out = child.wait_with_output().expect("llvm-mc runs");
    assert!(out.status.success(), "{name}: llvm-mc: {}", String::from_utf8_lossy(&out.stderr));
    let copied = Command::new("llvm-objcopy")
        .args(["-O", "binary", "--only-section=.text"])
        .arg(&object)
        .arg(&binary)
        .status()
        .expect("llvm-objcopy on PATH");
    assert!(copied.success(), "{name}: llvm-objcopy failed");
    let bytes = std::fs::read(&binary).expect("the code is read back");
    bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect()
}

/// A console compute program of one thread around `body`, after
/// `larp-shader`'s `buffer_tests`: four root constants in `s0..s3` and
/// `v1..v4`, a raw buffer's descriptor from a table in `s[8:11]`; `v0`,
/// `v5..v7`, `s12..s15`, SCC and VCC hold values the body may read, and
/// `v0` is stored to the buffer after `body` and `tail`.
pub fn around(body: &[u32], tail: &[u32]) -> Vec<u32> {
    let v_mov = |dst: u32, src: u32| 0x7E00_0200 | dst << 17 | src;
    let s_mov = |dst: u32, src: u32| 0xBE80_0300 | dst << 16 | src;
    // s_mov_b32 s5, 0; s_load_dwordx4 s[8:11], s[4:5], 0
    let mut code = vec![s_mov(5, 0x80), 0x3D << 26 | 2 << 18 | 8 << 6 | 2, 125 << 25];
    code.extend((0..4).map(|i| v_mov(i + 1, i)));
    code.extend([v_mov(0, 0x101), v_mov(5, 0x101), v_mov(6, 0x102), v_mov(7, 0x103)]);
    code.extend((0..4).map(|i| s_mov(12 + i, i)));
    // s_cmp_eq_u32 s0, s1; v_cmp_eq_u32 vcc, v1, v2
    code.extend([0x17E << 23 | 0x06 << 16 | 1 << 8, 0x3E << 25 | 0xC2 << 17 | 2 << 9 | 0x101]);
    code.extend_from_slice(body);
    code.extend_from_slice(tail);
    // buffer_store_dword v0, off, s[8:11], 0
    code.extend([0x38 << 26 | 0x1C << 18, 0x80 << 24 | 2 << 16, S_ENDPGM]);
    code
}

/// The instructions [`around`] begins with.
pub const BEFORE_BODY: usize = 16;

/// What brings an instruction's result to `v0` in a program of
/// [`one_opcode_programs`]: a vector instruction's, a comparison's, a
/// scalar instruction's.
pub fn one_opcode_tails() -> [Vec<u32>; 3] {
    let v_mov = |dst: u32, src: u32| 0x7E00_0200 | dst << 17 | src;
    let vector = vec![v_mov(0, 0x105)];
    // v_cndmask_b32 v0, v1, v2, vcc
    let compared = vec![1 << 25 | 2 << 9 | 0x101];
    // s_cselect_b32 s14, s12, s13; v_mov_b32 v0, s14
    let scalar = vec![2 << 30 | 0x0a << 23 | 14 << 16 | 13 << 8 | 12, v_mov(0, 14)];
    [vector, compared, scalar]
}

/// One program for each opcode value of the encodings whose instructions
/// compute a value from registers, with its place in the encoding: the
/// instruction with register operands in [`around`], its result brought to
/// `v0` (a comparison's by a select on it).
pub fn one_opcode_programs() -> Vec<(String, Vec<u32>)> {
    let (v1, v2, v3) = (0x101, 0x102, 0x103);
    let [vector, compared, scalar] = one_opcode_tails();
    let mut list = Vec::new();
    let mut add = |what: String, body: &[u32], tail: &[u32]| list.push((what, around(body, tail)));
    for op in 0..0x3E {
        add(format!("VOP2 {op:#x}"), &[op << 25 | 5 << 17 | 2 << 9 | v1], &vector);
    }
    for op in 0..0x100 {
        add(format!("VOP1 {op:#x}"), &[0x3F << 25 | 5 << 17 | op << 9 | v1], &vector);
        add(format!("VOPC {op:#x}"), &[0x3E << 25 | op << 17 | 2 << 9 | v1], &compared);
        add(format!("SOP1 {op:#x}"), &[0x17D << 23 | 12 << 16 | op << 8], &scalar);
    }
    for op in 0..0x400 {
        add(format!("VOP3 {op:#x}"), &[0x35 << 26 | op << 16 | 5, v1 | v2 << 9 | v3 << 18], &vector);
    }
    for op in 0..0x80 {
        add(format!("VOP3P {op:#x}"), &[0x33 << 26 | op << 16 | 5, v1 | v2 << 9 | v3 << 18], &vector);
        add(format!("SOPC {op:#x}"), &[0x17E << 23 | op << 16 | 1 << 8], &scalar);
    }
    for op in 0..0x60 {
        add(format!("SOP2 {op:#x}"), &[2 << 30 | op << 23 | 12 << 16 | 2 << 8], &scalar);
    }
    for op in 0..0x1D {
        add(format!("SOPK {op:#x}"), &[0xB << 28 | op << 23 | 12 << 16 | 5], &scalar);
    }
    list
}

/// The name our decoder gives the instruction of a program of
/// [`one_opcode_programs`].
pub fn opcode_name(code: &[u32]) -> &'static str {
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
    larp_shader::gfx10::decode(&bytes).ok().and_then(|list| list.get(BEFORE_BODY).and_then(|i| i.name())).unwrap_or("unnamed")
}

/// How vkd3d-proton binds raw and structured buffers: storage buffers
/// where the device aligns them to 16 bytes or less, texel buffers
/// elsewhere.
pub const BUFFERS: [(&str, &[&str]); 2] = [("storage buffers", &["--ssbo-uav", "--ssbo-srv"]), ("texel buffers", &[])];

/// The converter's command for the DXIL in `dxil`, a translation of
/// `stage` for hosts whose widest wave is `wave` bound as `bindings` says
/// ([`bindings`]), with buffers bound as `buffers` (of [`BUFFERS`]).
pub fn conversion(converter: &Path, dxil: &Path, spirv: &Path, stage: HwStage, wave: u32, bindings: &[String], buffers: &[&str]) -> Command {
    let mut command = Command::new(converter);
    command.arg(dxil).arg("--output").arg(spirv);
    // Heaps and tables as vkd3d-proton has them, and what it enables for
    // every device (`libs/vkd3d/device.c`, the shader extensions).
    command.args(["--bindless", "--enable-shader-demote", "--enable-shader-i8-dot", "--typed-uav-read-without-format"]);
    command.args(buffers).args(bindings);
    if stage == HwStage::Cs {
        let wave = wave.to_string();
        command.args(["--subgroup-size", &wave, &wave]);
    }
    command
}
