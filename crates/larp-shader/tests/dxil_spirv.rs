//! The DXIL this translator writes, through the converter that reads it on
//! Linux: `dxil-spirv` (HansKristian-Work, MIT), which vkd3d-proton carries
//! as a submodule and runs on every DXIL shader an application gives it
//! (`libs/vkd3d-shader/dxil.c`). On Windows D3D12 itself reads our
//! containers; under Proton this converter does, and a module it refuses or
//! turns into SPIR-V that is not valid is a pipeline that fails there only.
//!
//! No game file may be read here, so the console programs are made here:
//!
//! - one compute program for each opcode of the arithmetic encodings
//!   ([`one_opcode_programs`]), of which those that translate are taken;
//! - the programs of `dxil_spirv/programs.rs`, written in assembly for what
//!   one instruction does not reach (branches, loops, lane masks, buffers
//!   and images, each stage), assembled by `llvm-mc`;
//! - the shaders the translator writes with no console program behind them
//!   (`rect_list_gs`, `quad_mask_ps`) and the quad mask variant of the
//!   pixel programs.
//!
//! Each translation goes through the converter's own command line with its
//! `--validate` (the SPIRV-Tools it vendors at its pinned commit, for
//! Vulkan 1.3, as its own tests use it), twice: with raw and structured
//! buffers as storage buffers and as texel buffers, the two ways
//! vkd3d-proton binds them by the device's storage buffer alignment
//! (`libs/vkd3d/state.c`, `vkd3d_bindless_state_get_bindless_flags`). The
//! bindings are named to the converter as `larp-gpu` declares them in its
//! root signature (`pipeline/host.rs`): the user data as root constants,
//! root views as root descriptors, the rest through the heaps.
//!
//! What this is not: the converter's options are its command line's, not
//! the ones vkd3d-proton sets for a device, and nothing runs the SPIR-V.
//! [`KNOWN`] is what fails today: the test fails on a failure that is not
//! in it, and on a line of it that fails no more.
//!
//! Needs `LARP_DXIL_SPIRV` (the `dxil-spirv` executable; else the one on
//! `PATH`), and `llvm-mc` and `llvm-objcopy` (LLVM 18) on `PATH`.

#[path = "dxil_spirv/container.rs"]
mod container;
#[path = "dxil_spirv/programs.rs"]
mod programs;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use container::{Shape, Stage, TABLE, UAV};
use larp_shader::emit::{self, HostShader};
use larp_shader::{HwStage, ShaderError};

/// What fails today, with the reason for each.
const KNOWN: &str = include_str!("dxil_spirv/known.txt");
/// The programs of one opcode that translate today. Fewer is a translator
/// that lost an opcode, which this test would otherwise pass in silence.
const ONE_OPCODE_FLOOR: usize = 694;
const S_ENDPGM: u32 = 0xBF81_0000;
/// How a line of [`KNOWN`] ends for a program the translator panics at.
const PANICS: &str = ": the translator panics";

/// A translation to convert.
struct Case {
    name: String,
    stage: HwStage,
    dxil: Vec<u8>,
    /// What the host binds for it, as the converter's command line says it.
    bindings: Vec<String>,
    /// The widest wave of the host it was translated for.
    wave: u32,
}

impl Case {
    fn of(name: String, shader: HostShader, wave: u32) -> Self {
        let bindings = bindings(&shader);
        Case { name, stage: shader.stage, dxil: shader.dxil, bindings, wave }
    }
}

/// The root signature `larp-gpu` makes for a translated shader
/// (`pipeline/host.rs`), as the converter's options: the user data is root
/// constants; a root view is a root descriptor, but the title's root UAVs
/// and the lists of table slots, which are tables of one view (and so, to
/// the converter, views in the heap like any other).
fn bindings(shader: &HostShader) -> Vec<String> {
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

/// How vkd3d-proton binds raw and structured buffers: storage buffers
/// where the device aligns them to 16 bytes or less, texel buffers
/// elsewhere.
const BUFFERS: [(&str, &[&str]); 2] = [("storage buffers", &["--ssbo-uav", "--ssbo-srv"]), ("texel buffers", &[])];

/// The converter's refusal of `case`, or what its validator says of the
/// SPIR-V, with buffers bound as `buffers`.
fn convert(converter: &Path, folder: &Path, n: usize, case: &Case, buffers: &[&str]) -> Result<(), String> {
    let dxil = folder.join(format!("{n}.dxil"));
    let spirv = folder.join(format!("{n}.spv"));
    std::fs::write(&dxil, &case.dxil).expect("the DXIL is written");
    let mut command = Command::new(converter);
    command.arg(&dxil).arg("--validate").arg("--output").arg(&spirv);
    // Heaps and tables as vkd3d-proton has them, and what it enables for
    // every device (`libs/vkd3d/device.c`, the shader extensions).
    command.args(["--bindless", "--enable-shader-demote", "--enable-shader-i8-dot", "--typed-uav-read-without-format"]);
    command.args(buffers).args(&case.bindings);
    if case.stage == HwStage::Cs {
        let wave = case.wave.to_string();
        command.args(["--subgroup-size", &wave, &wave]);
    }
    let out = command.output().unwrap_or_else(|e| panic!("{}: {e}", converter.display()));
    let written = std::fs::metadata(&spirv).is_ok_and(|m| m.len() > 0);
    // The first line says what failed.
    let said = String::from_utf8_lossy(&out.stderr);
    let said = said.lines().find(|l| !l.trim().is_empty()).unwrap_or("nothing said").trim().to_owned();
    match (out.status.success(), written) {
        (true, true) => Ok(()),
        (true, false) => Err("no SPIR-V written".to_owned()),
        (false, _) => Err(said),
    }
}

/// `source` assembled for the console's GPU generation.
fn assemble(folder: &Path, name: &str, wave64: bool, source: &str) -> Vec<u32> {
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
fn around(body: &[u32], tail: &[u32]) -> Vec<u32> {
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
const BEFORE_BODY: usize = 16;

/// One program for each opcode value of the encodings whose instructions
/// compute a value from registers, with its place in the encoding: the
/// instruction with register operands in [`around`], its result brought to
/// `v0` (a comparison's by a select on it).
fn one_opcode_programs() -> Vec<(String, Vec<u32>)> {
    let v_mov = |dst: u32, src: u32| 0x7E00_0200 | dst << 17 | src;
    let (v1, v2, v3) = (0x101, 0x102, 0x103);
    let vector = [v_mov(0, 0x105)];
    // v_cndmask_b32 v0, v1, v2, vcc
    let compared = [1 << 25 | 2 << 9 | v1];
    // s_cselect_b32 s14, s12, s13; v_mov_b32 v0, s14
    let scalar = [2 << 30 | 0x0a << 23 | 14 << 16 | 13 << 8 | 12, v_mov(0, 14)];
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
fn opcode_name(code: &[u32]) -> &'static str {
    let bytes: Vec<u8> = code.iter().flat_map(|w| w.to_le_bytes()).collect();
    larp_shader::gfx10::decode(&bytes).ok().and_then(|list| list.get(BEFORE_BODY).and_then(|i| i.name())).unwrap_or("unnamed")
}

/// A translation, or `None` where the translator panics (an assertion of
/// its own: the test's build has them).
fn translated(translate: impl FnOnce() -> Result<HostShader, ShaderError> + std::panic::UnwindSafe) -> Option<Result<HostShader, ShaderError>> {
    std::panic::catch_unwind(translate).ok()
}

#[test]
#[ignore = "needs dxil-spirv (LARP_DXIL_SPIRV or PATH), llvm-mc and llvm-objcopy (LLVM 18)"]
fn translations_convert_to_valid_spirv() {
    let converter = std::env::var_os("LARP_DXIL_SPIRV").map_or_else(|| PathBuf::from("dxil-spirv"), PathBuf::from);
    // Said once, before the threads below would each say it.
    if let Err(e) = Command::new(&converter).arg("--help").output() {
        panic!("the converter {}: {e}", converter.display());
    }
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("dxil_spirv");
    // Nothing to do if an earlier run left none.
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("a folder for the files");

    let written = programs::all();
    let assembled: Vec<Vec<u32>> = written.iter().map(|p| assemble(&folder, p.name, p.shape.wave64, p.source)).collect();

    let mut cases = Vec::new();
    let mut said = Vec::new();
    // (a panic of the translator is said below, once, by its program)
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));

    // The host's widest wave is what `larp-gpu` tells the translator of
    // the adapter; a console program of 32-lane waves reads it nowhere.
    emit::set_host_max_wave(32);
    let shape = Shape::compute(8, 5 << 1, [1, 1, 1]).constants(4, 0, 0).param(TABLE, 4, 1).used(UAV, TABLE, 0, 4, 4, 1);
    let mut one_opcode = 0;
    for (what, code) in one_opcode_programs() {
        let container = shape.container(&code);
        match translated(|| emit::translate(&container)) {
            Some(Ok(shader)) => {
                one_opcode += 1;
                cases.push(Case::of(format!("{what} {}", opcode_name(&code)), shader, 32));
            }
            // Most opcode values are no instruction, or one a program of
            // this shape cannot hold.
            Some(Err(_)) => {}
            None => said.push(format!("{what} {}{PANICS}", opcode_name(&code))),
        }
    }
    if one_opcode < ONE_OPCODE_FLOOR {
        said.push(format!("{one_opcode} programs of one opcode translate, {ONE_OPCODE_FLOOR} did"));
    }

    for (p, code) in written.iter().zip(&assembled) {
        let container = p.shape.container(code);
        // A console wave of 64 lanes is translated by what the host's
        // waves are; every other program once.
        let hosts: &[u32] = if p.shape.wave64 { &[64, 32] } else { &[32] };
        for &wave in hosts {
            emit::set_host_max_wave(wave);
            let name = if p.shape.wave64 { format!("{} for waves of {wave}", p.name) } else { p.name.to_owned() };
            let mut take = |name: String, r: Option<Result<HostShader, ShaderError>>| match r {
                Some(Ok(shader)) => cases.push(Case::of(name, shader, wave)),
                Some(Err(e)) => said.push(format!("{name}: does not translate: {e}")),
                None => said.push(format!("{name}{PANICS}")),
            };
            if p.shape.stage == Stage::Pixel {
                take(format!("{name}, quad masked"), translated(|| emit::translate_quad_masked(&container)));
            }
            take(name, translated(|| emit::translate(&container)));
        }
    }
    let handwritten = cases.len() - one_opcode;

    // The shaders with no console program behind them, for what the
    // written programs make: a geometry shader for each vertex program
    // with each pixel program and with none, and the pixel stage of the
    // quad mask variant of a pipeline that has none.
    let (mut vertex, mut pixel) = (Vec::new(), vec![None]);
    for case in &cases[one_opcode..] {
        match case.stage {
            HwStage::Vs => vertex.push(case),
            HwStage::Ps => pixel.push(Some(case)),
            _ => {}
        }
    }
    let mut own = Vec::new();
    for vs in vertex {
        for ps in &pixel {
            let name = format!("the rectangle list's geometry shader for [{}] and [{}]", vs.name, ps.map_or("no pixel shader", |p| &p.name));
            match std::panic::catch_unwind(|| emit::rect_list_gs(&vs.dxil, ps.map(|p| &p.dxil[..]))) {
                Ok(Ok(dxil)) => own.push(Case { name, stage: HwStage::Gs, dxil, bindings: Vec::new(), wave: 32 }),
                Ok(Err(e)) => said.push(format!("{name}: is not made: {e}")),
                Err(_) => said.push(format!("{name}{PANICS}")),
            }
        }
        let name = format!("the quad mask's pixel shader for [{}]", vs.name);
        match translated(|| emit::quad_mask_ps(&vs.dxil)) {
            Some(Ok(shader)) => own.push(Case::of(name, shader, 32)),
            Some(Err(e)) => said.push(format!("{name}: is not made: {e}")),
            None => said.push(format!("{name}{PANICS}")),
        }
    }
    std::panic::set_hook(hook);
    let made = own.len();
    cases.extend(own);

    let failures = Mutex::new(Vec::new());
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some(case) = cases.get(n / BUFFERS.len()) else { break };
                    let (buffers, flags) = BUFFERS[n % BUFFERS.len()];
                    if let Err(why) = convert(&converter, &folder, n, case, flags) {
                        failures.lock().expect("no thread panicked").push((n, format!("{}, {buffers}: {why}", case.name)));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().expect("no thread panicked");
    failures.sort();
    said.extend(failures.into_iter().map(|(_, line)| line));

    let known: Vec<&str> = KNOWN.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let new: Vec<&str> = said.iter().map(String::as_str).filter(|s| !known.contains(s)).collect();
    // (a build without assertions has none of the translator to stop at)
    let expected = |k: &&str| cfg!(debug_assertions) || !k.ends_with(PANICS);
    let gone: Vec<&str> = known.iter().copied().filter(expected).filter(|k| !said.iter().any(|s| s == k)).collect();
    println!(
        "{} translations ({one_opcode} of one opcode, {handwritten} of {} written programs, {made} of the translator's own shaders for them), each converted with {} bindings of buffers",
        cases.len(),
        written.len(),
        BUFFERS.len()
    );
    assert!(
        new.is_empty() && gone.is_empty(),
        "{} failures that are not in known.txt:\n{}\n{} lines of known.txt fail no more:\n{}",
        new.len(),
        new.join("\n"),
        gone.len(),
        gone.join("\n")
    );
    // Kept when the test fails: the files are what to look at.
    let _ = std::fs::remove_dir_all(&folder);
}
