//! What a translation costs in instructions: the console program's decoded
//! instructions against the DXIL the translator writes for it and, with
//! `dxil-spirv`, the SPIR-V vkd3d-proton's converter makes of that.
//!
//! ```text
//! cargo run --release -p larp-shader --example shader_cost -- [options] [paths]
//!   --fixtures           the programs of `tests/dxil_spirv` (needs llvm-mc, llvm-objcopy)
//!   --opcodes            with --fixtures: each one-opcode program's DXIL over the frame's
//!   --hash <hex>         only the containers whose BLAKE3 begins so (the 16 digits the
//!                        log names a shader by); may be given several times
//!   --host-wave <n>      the host's widest wave (64; 32 for hosts of 32-lane waves)
//!   --view-heap <slots>  translate as `larp-gpu` does for a host view heap of so many
//!                        slots (2097152 on AMD, 1000000 on NVIDIA): view indices are
//!                        clamped to its null slots (none: no clamp, as offline)
//!   --dxil-spirv <path>  convert too (else `LARP_DXIL_SPIRV`; none: no SPIR-V columns)
//!   --spirv-opt <path>   and count once more after `spirv-opt -O`
//!   --list               one line per program
//!   --kinds              with --list: each program's DXIL by kind and console code by name
//!                        (always for the programs --hash names)
//!   --worst <n>          the n programs with the highest ratio (10)
//!   --jobs <n>           worker threads (every core)
//! ```
//!
//! Paths are files or folders; containers are found in them as `larp
//! translate` finds them (SGD5 records and containers stored as they are).
//! Needs `llvm-bcanalyzer` on `PATH`. Only counts are printed: no byte of a
//! program, original or translated, leaves the temporary folder, which is
//! removed.
//!
//! The counts are static: an instruction in a loop counts once, like one
//! behind a branch not taken. "Work" leaves out what no card runs: on the
//! console side moves, waits and the program's end; of the DXIL casts
//! between types of one size, joins, the picking of a call's results,
//! handles and plain jumps; of the SPIR-V the same and its address and
//! composite instructions. The translation's settings are the defaults of
//! a process that is not `larp-gpu` (`LARP_SHADER_OPT` is read; the view
//! heap's limits are the defaults, not a host's, without `--view-heap`).

#[path = "../../tests/dxil_spirv/container.rs"]
#[allow(dead_code)]
mod container;
mod dxil;
#[path = "../../tests/dxil_spirv/fixtures.rs"]
#[allow(dead_code)]
mod fixtures;
#[path = "../../tests/dxil_spirv/programs.rs"]
#[allow(dead_code)]
mod programs;
mod spirv;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use larp_shader::emit::{self, HostShader};
use larp_shader::gfx10::{self, Encoding};
use larp_shader::{Container, FourCC, HwStage, native_programs};

/// The classes the three counts are summed by.
const CLASSES: [&str; 9] = ["arithmetic", "memory", "sample", "image", "branch", "io", "wave", "handle", "free"];

type Classes = BTreeMap<&'static str, u64>;

fn work(classes: &Classes) -> u64 {
    classes.iter().filter(|(k, _)| !matches!(**k, "free" | "handle")).map(|(_, n)| n).sum()
}

/// A console instruction's class.
fn console_class(encoding: Encoding, name: &str) -> &'static str {
    match encoding {
        Encoding::Sopp if name.starts_with("s_branch") || name.starts_with("s_cbranch") => "branch",
        Encoding::Sopp => "free",
        Encoding::Smem | Encoding::Mubuf | Encoding::Mtbuf | Encoding::Ds | Encoding::Flat | Encoding::Global | Encoding::Scratch => "memory",
        Encoding::Mimg if name.starts_with("image_sample") || name.starts_with("image_gather") => "sample",
        Encoding::Mimg => "image",
        Encoding::Vintrp | Encoding::Exp => "io",
        _ if matches!(name, "v_mov_b32" | "s_mov_b32" | "s_mov_b64" | "s_movk_i32" | "v_nop") => "free",
        _ => "arithmetic",
    }
}

/// A DXIL instruction's class, by the kind `dxil::count` gives it.
fn dxil_class(kind: &str) -> &'static str {
    let Some(call) = kind.strip_prefix("call ") else {
        return match kind {
            "cast bitcast" | "phi" | "extractvalue" | "return" | "branch" | "unreachable" => "free",
            "branch conditional" | "branch switch" => "branch",
            k if k.starts_with("memory") => "memory",
            _ => "arithmetic",
        };
    };
    match call {
        "createHandle" | "createHandleFromBinding" | "createHandleFromHeap" | "annotateHandle" | "createHandleForLib" => "handle",
        "bufferLoad" | "rawBufferLoad" | "bufferStore" | "rawBufferStore" | "cbufferLoad" | "cbufferLoadLegacy" | "atomicBinOp" | "atomicCompareExchange" | "bufferUpdateCounter" => "memory",
        "calculateLOD" => "sample",
        c if c.starts_with("sample") || c.starts_with("textureGather") => "sample",
        "textureLoad" | "textureStore" | "textureStoreSample" | "getDimensions" | "texture2DMSGetSamplePosition" | "renderTargetGetSampleCount" => "image",
        c if c.starts_with("wave") || c.starts_with("quad") => "wave",
        c if c.starts_with("rayQuery") || c.starts_with("allocateRayQuery") => "image",
        "loadInput" | "storeOutput" | "storeVertexOutput" | "storePrimitiveOutput" | "emitIndices" | "setMeshOutputCounts" | "attributeAtVertex" | "discard" | "threadId" | "threadIdInGroup" | "groupId"
        | "flattenedThreadIdInGroup" | "coverage" | "innerCoverage" | "primitiveID" | "sampleIndex" | "viewID" | "isHelperLane" | "barrier" | "emitStream" | "cutStream" => "io",
        c if c.starts_with("eval") => "io",
        _ => "arithmetic",
    }
}

fn spirv_class(kind: &str) -> &'static str {
    match kind {
        "extended math" | "arithmetic" | "select" | "compare" | "cast" | "derivative" | "function call" => "arithmetic",
        "memory load" | "memory store" | "memory atomic" => "memory",
        "image sample" => "sample",
        "image fetch" | "image store" | "image query" | "ray query" => "image",
        "branch conditional" | "kill" => "branch",
        "wave" | "barrier" => "wave",
        "image handle" => "handle",
        _ => "free",
    }
}

/// One program's counts.
struct Row {
    name: String,
    stage: HwStage,
    console: Classes,
    console_total: u64,
    console_names: BTreeMap<&'static str, u64>,
    dxil: Classes,
    dxil_total: u64,
    dxil_wide: u64,
    dxil_kinds: BTreeMap<String, u64>,
    /// As converted, and after `spirv-opt -O`.
    spirv: [Option<(Classes, u64, BTreeMap<&'static str, u64>)>; 2],
}

impl Row {
    /// The translation's work over the console program's.
    fn ratio(&self) -> f64 {
        work(&self.dxil) as f64 / work(&self.console).max(1) as f64
    }
    fn spirv_ratio(&self, n: usize) -> Option<f64> {
        self.spirv[n].as_ref().map(|s| work(&s.0) as f64 / work(&self.console).max(1) as f64)
    }
}

struct Tools {
    folder: PathBuf,
    converter: Option<PathBuf>,
    optimizer: Option<PathBuf>,
    wave: u32,
}

fn run(command: &mut Command) -> Result<Vec<u8>, String> {
    let out = command.stdin(Stdio::null()).output().map_err(|e| format!("{:?}: {e}", command.get_program()))?;
    if !out.status.success() {
        let said = String::from_utf8_lossy(&out.stderr);
        return Err(format!("{:?}: {}", command.get_program(), said.lines().find(|l| !l.trim().is_empty()).unwrap_or("failed")));
    }
    Ok(out.stdout)
}

fn spirv_counts(path: &Path) -> Result<(Classes, u64, BTreeMap<&'static str, u64>), String> {
    let counts = spirv::count(&std::fs::read(path).map_err(|e| e.to_string())?)?;
    let mut classes = Classes::new();
    for (kind, n) in &counts.kinds {
        *classes.entry(spirv_class(kind)).or_default() += n;
    }
    Ok((classes, counts.total, counts.kinds))
}

/// The counts of the console program in `container` and of its translation.
fn row(tools: &Tools, n: usize, name: String, container: &[u8]) -> Result<Row, String> {
    let parsed = Container::parse(container).map_err(|e| e.to_string())?;
    let part = parsed.part(FourCC::DXIL).ok_or("no DXIL part")?;
    // The program `emit::translate` takes.
    let native = native_programs(part.data)
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|p| matches!(p.stage, HwStage::Vs | HwStage::Ps | HwStage::Cs | HwStage::Ms))
        .ok_or("no vertex, pixel, compute or mesh program")?;
    let decoded = gfx10::decode(&native.code).map_err(|e| e.to_string())?;
    let (mut console, mut console_names) = (Classes::new(), BTreeMap::new());
    for i in &decoded {
        let name = i.name().unwrap_or("unnamed");
        *console.entry(console_class(i.encoding, name)).or_default() += 1;
        *console_names.entry(name).or_default() += 1;
    }
    let shader: HostShader = std::panic::catch_unwind(|| emit::translate(container)).map_err(|_| "the translator panics".to_owned())?.map_err(|e| format!("does not translate: {e}"))?;
    let host = Container::parse(&shader.dxil).map_err(|e| e.to_string())?;
    let program = larp_shader::DxilProgram::parse(host.part(FourCC::DXIL).ok_or("a translation without a DXIL part")?.data).map_err(|e| e.to_string())?;
    let bitcode = tools.folder.join(format!("{n}.bc"));
    std::fs::write(&bitcode, program.bitcode).map_err(|e| e.to_string())?;
    let dump = run(Command::new("llvm-bcanalyzer").arg("-dump").arg(&bitcode))?;
    let counted = dxil::count(&String::from_utf8_lossy(&dump))?;
    let mut dxil = Classes::new();
    for (kind, n) in &counted.kinds {
        *dxil.entry(dxil_class(kind)).or_default() += n;
    }
    let mut spirv = [None, None];
    if let Some(converter) = &tools.converter {
        let (file, out) = (tools.folder.join(format!("{n}.dxil")), tools.folder.join(format!("{n}.spv")));
        std::fs::write(&file, &shader.dxil).map_err(|e| e.to_string())?;
        // Buffers as storage buffers: how vkd3d-proton binds them on a
        // card that aligns them to 16 bytes or less.
        run(&mut fixtures::conversion(converter, &file, &out, shader.stage, tools.wave, &fixtures::bindings(&shader), fixtures::BUFFERS[0].1))?;
        spirv[0] = Some(spirv_counts(&out)?);
        if let Some(optimizer) = &tools.optimizer {
            let better = tools.folder.join(format!("{n}.opt.spv"));
            run(Command::new(optimizer).arg("-O").arg(&out).arg("-o").arg(&better))?;
            spirv[1] = Some(spirv_counts(&better)?);
            let _ = std::fs::remove_file(better);
        }
        let _ = (std::fs::remove_file(file), std::fs::remove_file(out));
    }
    let _ = std::fs::remove_file(bitcode);
    Ok(Row {
        name,
        stage: native.stage,
        console_total: decoded.len() as u64,
        console,
        console_names,
        dxil,
        dxil_total: counted.total,
        dxil_wide: counted.wide,
        dxil_kinds: counted.kinds,
        spirv,
    })
}

/// The containers in the files under `paths`, each once by its BLAKE3,
/// named by that hash's first 16 digits; only those `hashes` begin, if any.
fn containers(paths: &[PathBuf], hashes: &[String]) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut folders: Vec<PathBuf> = paths.to_vec();
    while let Some(path) = folders.pop() {
        match std::fs::read_dir(&path) {
            Ok(entries) => folders.extend(entries.flatten().map(|e| e.path())),
            Err(_) => files.push(path),
        }
    }
    files.sort();
    let (mut seen, mut out) = (HashSet::new(), Vec::new());
    for path in files {
        // (as `larp translate`: a file above 2 GiB is not read whole)
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 2 << 30) {
            eprintln!("{}: skipped, above 2 GiB", path.display());
            continue;
        }
        let Ok(data) = std::fs::read(&path) else { continue };
        let mut take = |bytes: &[u8]| {
            let hash = blake3::hash(bytes);
            let hex = hash.to_hex();
            if (hashes.is_empty() || hashes.iter().any(|h| hex.starts_with(h.as_str()))) && seen.insert(*hash.as_bytes()) {
                out.push((hex[..16].to_owned(), bytes.to_vec()));
            }
        };
        if larp_game::sgd5::is_sgd5(&data) {
            for record in larp_game::sgd5::records(&data) {
                if let Some(bytes) = record.unpack() {
                    take(&bytes);
                }
            }
        }
        for offset in memchr::memmem::find_iter(&data, b"DXBC") {
            if let Ok(c) = Container::parse(&data[offset..]) {
                take(&data[offset..offset + c.size]);
            }
        }
    }
    out
}

/// The repository's own programs: one for each opcode that translates, and
/// the written ones.
fn fixture_containers(folder: &Path, wave: u32) -> Vec<(String, Vec<u8>)> {
    use container::{Shape, TABLE, UAV};
    let mut out = Vec::new();
    let shape = Shape::compute(8, 5 << 1, [1, 1, 1]).constants(4, 0, 0).param(TABLE, 4, 1).used(UAV, TABLE, 0, 4, 4, 1);
    // The frames the one-opcode programs have, with no instruction in them.
    for (frame, tail) in FRAMES.iter().zip(fixtures::one_opcode_tails()) {
        out.push(((*frame).to_owned(), shape.container(&fixtures::around(&[], &tail))));
    }
    for (what, code) in fixtures::one_opcode_programs() {
        out.push((format!("{what} {}", fixtures::opcode_name(&code)), shape.container(&code)));
    }
    for p in programs::all() {
        if p.shape.wave64 && wave != 64 {
            continue;
        }
        let code = fixtures::assemble(folder, &format!("written-{}", out.len()), p.shape.wave64, p.source);
        out.push((p.name.to_owned(), p.shape.container(&code)));
    }
    out
}

/// The one-opcode programs' frames by what brings the result to `v0`
/// (`fixtures::one_opcode_tails`), and which encodings have each.
const FRAMES: [&str; 3] = ["the frame of a vector instruction", "the frame of a comparison", "the frame of a scalar instruction"];

fn frame_of(name: &str) -> Option<usize> {
    let encoding = name.split(' ').next()?;
    match encoding {
        "VOP1" | "VOP2" | "VOP3" | "VOP3P" => Some(0),
        "VOPC" => Some(1),
        "SOP1" | "SOP2" | "SOPC" | "SOPK" => Some(2),
        _ => None,
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn classes_line(classes: &Classes) -> String {
    CLASSES.iter().map(|c| format!("{c} {}", classes.get(c).copied().unwrap_or(0))).collect::<Vec<_>>().join(", ")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (mut paths, mut hashes) = (Vec::new(), Vec::new());
    let (mut use_fixtures, mut opcodes, mut list, mut kinds_too) = (false, false, false, false);
    let (mut wave, mut worst) = (64u32, 10usize);
    let mut jobs = std::thread::available_parallelism().map_or(1, usize::from);
    let mut converter = std::env::var_os("LARP_DXIL_SPIRV").map(PathBuf::from);
    let mut optimizer = None;
    while let Some(arg) = args.next() {
        let mut value = |what: &str| args.next().unwrap_or_else(|| panic!("{what} takes a value"));
        match arg.as_str() {
            "--fixtures" => use_fixtures = true,
            "--opcodes" => opcodes = true,
            "--list" => list = true,
            "--kinds" => kinds_too = true,
            "--hash" => hashes.push(value("--hash").to_lowercase()),
            "--host-wave" => wave = value("--host-wave").parse().expect("--host-wave: a number"),
            "--view-heap" => {
                // (`larp-gpu`'s `descriptor/host.rs`: the last slot is null, and the
                // title's slots end 2 + 2^17 + 2^18 slots before the heap's end)
                let slots: u32 = value("--view-heap").parse().expect("--view-heap: a number");
                emit::set_view_heap_limit(slots - 1);
                emit::set_view_title_limit(slots.saturating_sub(2 + (1 << 17) + (1 << 18)));
            }
            "--worst" => worst = value("--worst").parse().expect("--worst: a number"),
            "--jobs" => jobs = value("--jobs").parse().expect("--jobs: a number"),
            "--dxil-spirv" => converter = Some(PathBuf::from(value("--dxil-spirv"))),
            "--spirv-opt" => optimizer = Some(PathBuf::from(value("--spirv-opt"))),
            _ => paths.push(PathBuf::from(arg)),
        }
    }
    emit::set_host_max_wave(wave);
    let folder = std::env::temp_dir().join(format!("larp-shader-cost-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a temporary folder");
    let tools = Tools { folder: folder.clone(), converter, optimizer, wave };

    let mut found = containers(&paths, &hashes);
    if use_fixtures {
        found.extend(fixture_containers(&folder, wave));
    }
    println!("{} containers, translated for hosts whose widest wave is {wave}, clean-up passes {:#x}", found.len(), emit::shader_opt());
    for h in &hashes {
        if !found.iter().any(|(name, _)| h.starts_with(name.as_str()) || name.starts_with(h.as_str())) {
            println!("{h}: not found under the paths given");
        }
    }

    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let (rows, failed) = (Mutex::new(Vec::new()), Mutex::new(BTreeMap::<String, (usize, String)>::new()));
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..jobs.max(1) {
            scope.spawn(|| {
                loop {
                    let n = next.fetch_add(1, Ordering::Relaxed);
                    let Some((name, bytes)) = found.get(n) else { break };
                    match row(&tools, n, name.clone(), bytes) {
                        Ok(r) => rows.lock().expect("no thread panicked").push((n, r)),
                        Err(why) => {
                            // By reason, without the place in the code.
                            let key = why.split(" at 0x").next().unwrap_or(&why).to_owned();
                            let mut failed = failed.lock().expect("no thread panicked");
                            let entry = failed.entry(key).or_insert((0, name.clone()));
                            entry.0 += 1;
                        }
                    }
                }
            });
        }
    });
    std::panic::set_hook(hook);
    let _ = std::fs::remove_dir_all(&folder);
    let mut rows = rows.into_inner().expect("no thread panicked");
    rows.sort_by_key(|(n, _)| *n);
    let rows: Vec<Row> = rows.into_iter().map(|(_, r)| r).collect();
    let failed = failed.into_inner().expect("no thread panicked");
    println!("{} counted, {} not:", rows.len(), failed.values().map(|f| f.0).sum::<usize>());
    for (why, (n, first)) in &failed {
        if !use_fixtures || opcodes {
            println!("  {n} x {why} (first: {first})");
        }
    }

    if list || !hashes.is_empty() {
        for r in &rows {
            println!("{} {:?}: console {} ({}); DXIL {} ({}; {} on 64 bits); work x{:.2}", r.name, r.stage, r.console_total, classes_line(&r.console), r.dxil_total, classes_line(&r.dxil), r.dxil_wide, r.ratio());
            for (n, what) in ["SPIR-V", "SPIR-V after spirv-opt -O"].iter().enumerate() {
                if let Some((classes, total, _)) = &r.spirv[n] {
                    println!("    {what} {total} ({}); work x{:.2}", classes_line(classes), r.spirv_ratio(n).unwrap_or(0.0));
                }
            }
            if kinds_too || !hashes.is_empty() {
                let mut kinds: Vec<_> = r.dxil_kinds.iter().collect();
                kinds.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
                println!("    DXIL by kind: {}", kinds.iter().take(40).map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", "));
                let mut names: Vec<_> = r.console_names.iter().collect();
                names.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
                println!("    console by name: {}", names.iter().take(40).map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", "));
            }
        }
    }

    if opcodes {
        let frames: Vec<&Row> = FRAMES.iter().filter_map(|f| rows.iter().find(|r| r.name == *f)).collect();
        if frames.len() == FRAMES.len() {
            // What one instruction of each opcode adds to its frame.
            let mut by_name: BTreeMap<&str, (u64, i64, i64, i64)> = BTreeMap::new();
            for r in &rows {
                let Some(frame) = frame_of(&r.name).map(|f| frames[f]) else { continue };
                // (an opcode that takes a literal takes the frame's next
                // instruction for it: not one instruction more)
                if r.console_total != frame.console_total + 1 {
                    continue;
                }
                let Some(name) = r.name.rsplit(' ').next() else { continue };
                let spirv = |r: &Row| r.spirv[0].as_ref().map_or(0, |s| work(&s.0) as i64);
                let e = by_name.entry(name).or_default();
                e.0 += 1;
                e.1 += work(&r.dxil) as i64 - work(&frame.dxil) as i64;
                e.2 += r.dxil_wide as i64 - frame.dxil_wide as i64;
                e.3 += spirv(r) - spirv(frame);
            }
            let mut table: Vec<_> = by_name.into_iter().collect();
            table.sort_by(|a, b| (b.1.1 * a.1.0 as i64).cmp(&(a.1.1 * b.1.0 as i64)).then(a.0.cmp(b.0)));
            println!("one console instruction in its frame, by opcode name: DXIL work added (of it on 64 bits), SPIR-V work added; the mean where several encodings share a name");
            for (name, (n, dxil, wide, spirv)) in table {
                println!("  {name}: {:.1} ({:.1}), {:.1}", dxil as f64 / n as f64, wide as f64 / n as f64, spirv as f64 / n as f64);
            }
        }
    }

    for stage in [None, Some(HwStage::Vs), Some(HwStage::Ps), Some(HwStage::Cs), Some(HwStage::Ms)] {
        let of: Vec<&Row> = rows.iter().filter(|r| stage.is_none_or(|s| r.stage == s)).collect();
        if of.is_empty() {
            continue;
        }
        let what = stage.map_or("every stage".to_owned(), |s| format!("{s:?}"));
        let sum = |pick: &dyn Fn(&Row) -> Option<&Classes>| {
            let mut total = Classes::new();
            for r in &of {
                for (k, n) in pick(r).into_iter().flatten() {
                    *total.entry(*k).or_default() += n;
                }
            }
            total
        };
        let (console, dxil) = (sum(&|r| Some(&r.console)), sum(&|r| Some(&r.dxil)));
        println!("{what}: {} programs", of.len());
        println!("  console: {} instructions, work {} ({})", of.iter().map(|r| r.console_total).sum::<u64>(), work(&console), classes_line(&console));
        println!(
            "  DXIL: {} instructions, work {} ({}); {} on 64 bits; work over the console's x{:.2}",
            of.iter().map(|r| r.dxil_total).sum::<u64>(),
            work(&dxil),
            classes_line(&dxil),
            of.iter().map(|r| r.dxil_wide).sum::<u64>(),
            work(&dxil) as f64 / work(&console).max(1) as f64
        );
        for (n, name) in ["SPIR-V", "SPIR-V after spirv-opt -O"].iter().enumerate() {
            let spirv = sum(&|r| r.spirv[n].as_ref().map(|s| &s.0));
            if !spirv.is_empty() {
                println!("  {name}: work {} ({}); over the console's x{:.2}", work(&spirv), classes_line(&spirv), work(&spirv) as f64 / work(&console).max(1) as f64);
            }
        }
        let mut ratios: Vec<f64> = of.iter().map(|r| r.ratio()).collect();
        ratios.sort_by(f64::total_cmp);
        println!(
            "  DXIL work over the console's, by program: p10 x{:.2}, p50 x{:.2}, p90 x{:.2}, p99 x{:.2}, max x{:.2}",
            percentile(&ratios, 0.1),
            percentile(&ratios, 0.5),
            percentile(&ratios, 0.9),
            percentile(&ratios, 0.99),
            percentile(&ratios, 1.0)
        );
        if stage.is_none() {
            let mut kinds: BTreeMap<&str, u64> = BTreeMap::new();
            let mut names: BTreeMap<&str, u64> = BTreeMap::new();
            let mut spirv_kinds: [BTreeMap<&str, u64>; 2] = Default::default();
            for r in &of {
                for (k, n) in &r.dxil_kinds {
                    *kinds.entry(k).or_default() += n;
                }
                for (k, n) in &r.console_names {
                    *names.entry(k).or_default() += n;
                }
                for (n, s) in r.spirv.iter().enumerate() {
                    for (k, count) in s.iter().flat_map(|s| &s.2) {
                        *spirv_kinds[n].entry(k).or_default() += count;
                    }
                }
            }
            let top = |m: &BTreeMap<&str, u64>, n: usize| {
                let mut v: Vec<_> = m.iter().collect();
                v.sort_by_key(|(_, n)| std::cmp::Reverse(**n));
                v.iter().take(n).map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", ")
            };
            println!("  DXIL by kind: {}", top(&kinds, 60));
            println!("  console by name: {}", top(&names, 60));
            for (n, name) in ["SPIR-V", "SPIR-V after spirv-opt -O"].iter().enumerate() {
                if !spirv_kinds[n].is_empty() {
                    println!("  {name} by kind: {}", top(&spirv_kinds[n], 40));
                }
            }
            let mut by_ratio: Vec<&&Row> = of.iter().filter(|r| work(&r.console) >= 16).collect();
            by_ratio.sort_by(|a, b| b.ratio().total_cmp(&a.ratio()));
            println!("  the highest ratios, of programs with 16 instructions of work or more:");
            for r in by_ratio.iter().take(worst) {
                println!("    {} {:?}: console work {}, DXIL work {} ({}), x{:.2}", r.name, r.stage, work(&r.console), work(&r.dxil), classes_line(&r.dxil), r.ratio());
            }
        }
    }
}
