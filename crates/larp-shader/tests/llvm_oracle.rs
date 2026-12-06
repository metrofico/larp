//! The decoder's opcode names and instruction lengths against LLVM's AMDGPU
//! disassembler for the console's GPU generation (`-mcpu=gfx1030`).
//!
//! Our names come from Mesa's table (`gfx10/opcodes.rs`); LLVM's are a
//! second source, written independently. Every opcode value of every
//! encoding is one candidate, and again in each shape that adds dwords (a
//! literal, SDWA, DPP), since the length rules are ours by hand.
//!
//! LLVM refuses an instruction whose unused operand fields are not zero, and
//! which fields an opcode uses is not ours to say here, so a candidate is
//! laid out in several forms, each with other fields filled: LLVM names the
//! opcode if it reads any of them.
//!
//! All forms go through LLVM in one object: each at a multiple of
//! [`STRIDE`] dwords with zero dwords after it, which LLVM reads as one-dword
//! instructions, so a form read shorter or longer than we read it cannot
//! move the next one.
//!
//! What is compared, form by form where LLVM reads one: the name and the
//! length. An opcode with register operands must also be named by both or
//! by neither; a shape that adds dwords only where LLVM reads it (we do not
//! refuse shapes an opcode does not have). [`KNOWN`] is what differs today:
//! the test fails on a difference that is not in it, and on a line of it
//! that differs no more.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use larp_shader::gfx10::decode;

/// Dwords from one form to the next: more than the longest instruction (5)
/// plus the longest that could start in its last dword.
const STRIDE: usize = 12;
const S_ENDPGM: u32 = 0xBF81_0000;
/// The differences found so far, by kind and with what each means.
const KNOWN: &str = include_str!("llvm_oracle/known.txt");

struct Candidate {
    what: String,
    forms: Vec<Vec<u32>>,
    /// An opcode with register operands, which both sides name or neither.
    plain: bool,
}

/// A source operand code that makes the instruction one dword longer, with
/// the dword that follows.
const LONGER_VECTOR: [(&str, u32, u32); 5] = [
    ("literal", 0xFF, 0x3F80_0000),
    ("sdwa", 0xF9, 0x0606_0602),
    ("dpp16", 0xFA, 0xFF00_0002),
    ("dpp8", 0xE9, 0x0000_0002),
    ("dpp8 fetch-inactive", 0xEA, 0x0000_0002),
];

/// Every way of taking or leaving each of `fields`, or-ed together.
fn subsets(fields: &[u32]) -> Vec<u32> {
    (0..1u32 << fields.len())
        .map(|picked| fields.iter().enumerate().filter(|(i, _)| picked >> i & 1 != 0).fold(0, |w, (_, f)| w | f))
        .collect()
}

fn candidates() -> Vec<Candidate> {
    let mut list = Vec::new();
    let mut plain = |what: String, forms: Vec<Vec<u32>>| list.push(Candidate { what, forms, plain: true });
    // Vector registers as source operands are 0x100 + n. Scalar registers
    // are even: an operand of two dwords starts at one.
    let (v2, v3, v4) = (0x102, 0x103, 0x104);
    let buffer_address = 0x80 << 24 | 1 << 16 | 2 << 8 | 3;

    for op in 0..0x3E {
        let w = op << 25;
        plain(format!("VOP2 {op:#x}"), vec![vec![w | 1 << 17 | 2 << 9 | v3], vec![w]]);
    }
    for op in 0..0x100 {
        let w = 0x3F << 25 | op << 9;
        plain(format!("VOP1 {op:#x}"), vec![vec![w | 1 << 17 | v2], vec![w]]);
        let w = 0x3E << 25 | op << 17;
        plain(format!("VOPC {op:#x}"), vec![vec![w | 2 << 9 | v3], vec![w]]);
        let w = 0x17D << 23 | op << 8;
        plain(format!("SOP1 {op:#x}"), subsets(&[2 << 16, 4]).into_iter().map(|f| vec![w | f]).collect());
        let w = 0x36 << 26 | op << 18;
        let forms = subsets(&[1, 2 << 8, 3 << 16, 4 << 24]);
        plain(format!("DS {op:#x}"), forms.into_iter().map(|f| vec![w, f]).collect());
        let w = 0x38 << 26 | (op & 0x7F) << 18 | (op >> 7) << 25;
        plain(format!("MUBUF {op:#x}"), vec![vec![w, buffer_address], vec![w, 0]]);
        // With 0 to 3 dwords of address registers after the first two.
        let w = 0x3C << 26 | (op & 0x7F) << 18 | op >> 7;
        let mut forms = Vec::new();
        for dmask in [1, 0xF] {
            for extra in 0..=3usize {
                let mut form = vec![w | dmask << 8 | (extra as u32) << 1, buffer_address & 0x00FF_FFFF];
                form.resize(2 + extra, 0x0403_0201);
                forms.push(form);
            }
        }
        plain(format!("MIMG {op:#x}"), forms);
        let w = 0x3D << 26 | op << 18;
        let mut forms = Vec::new();
        for fields in subsets(&[1 << 17, 4 << 6, 2]) {
            for offset in [0, 0x7D << 25, 4 << 25] {
                forms.push(vec![w | fields, offset]);
            }
        }
        plain(format!("SMEM {op:#x}"), forms);
    }
    for op in 0..0x60 {
        let w = 2 << 30 | op << 23;
        plain(format!("SOP2 {op:#x}"), vec![vec![w | 2 << 16 | 6 << 8 | 4], vec![w]]);
    }
    for op in 0..0x1D {
        let w = 0xB << 28 | op << 23;
        plain(format!("SOPK {op:#x}"), vec![vec![w | 2 << 16], vec![w]]);
    }
    for op in 0..0x80 {
        let w = 0x17E << 23 | op << 16;
        plain(format!("SOPC {op:#x}"), vec![vec![w | 6 << 8 | 4], vec![w]]);
        plain(format!("SOPP {op:#x}"), vec![vec![0x17F << 23 | op << 16]]);
    }
    for op in 0..4 {
        plain(format!("VINTRP {op:#x}"), vec![vec![0x32 << 26 | 1 << 18 | op << 16 | 2]]);
    }
    for (encoding, top, ops) in [("VOP3P", 0x33, 0x80), ("VOP3", 0x35, 0x400)] {
        for op in 0..ops {
            let w = top << 26 | op << 16;
            let mut forms = vec![vec![w, 0]];
            forms.extend([v2, v2 | v3 << 9, v2 | v3 << 9 | v4 << 18].map(|sources| vec![w | 2, sources]));
            plain(format!("{encoding} {op:#x}"), forms);
        }
    }
    for (encoding, segment) in [("FLAT", 0), ("SCRATCH", 1), ("GLOBAL", 2)] {
        for op in 0..0x80 {
            let w = 0x37 << 26 | op << 18 | segment << 14;
            // The scalar address is s0, s2, or one of the two codes for none
            // (0x7D on this generation, 0x7F before it).
            let forms = subsets(&[3, 2 << 8, 0x7D << 16, 2 << 16, 1 << 24]);
            plain(format!("{encoding} {op:#x}"), forms.into_iter().map(|f| vec![w, f]).collect());
        }
    }
    for op in 0..0x10 {
        let w = 0x3A << 26 | (op & 7) << 16;
        let high = (op >> 3) << 21;
        plain(format!("MTBUF {op:#x}"), vec![vec![w, buffer_address | high], vec![w, high]]);
    }
    plain("EXP".to_owned(), vec![vec![0x3E << 26 | 0xF, 0x0403_0201]]);

    let mut longer = |what: String, form: Vec<u32>| list.push(Candidate { what, forms: vec![form], plain: false });
    for (form, src0, next) in LONGER_VECTOR {
        for op in 0..0x3E {
            longer(format!("VOP2 {op:#x} {form}"), vec![op << 25 | 1 << 17 | 2 << 9 | src0, next]);
        }
        for op in 0..0x100 {
            longer(format!("VOP1 {op:#x} {form}"), vec![0x3F << 25 | 1 << 17 | op << 9 | src0, next]);
            longer(format!("VOPC {op:#x} {form}"), vec![0x3E << 25 | op << 17 | 2 << 9 | src0, next]);
        }
    }
    for op in 0..0x60 {
        longer(format!("SOP2 {op:#x} literal"), vec![2 << 30 | op << 23 | 2 << 16 | 6 << 8 | 0xFF, 1]);
    }
    for op in 0..0x100 {
        longer(format!("SOP1 {op:#x} literal"), vec![0x17D << 23 | 2 << 16 | op << 8 | 0xFF, 1]);
    }
    for op in 0..0x80 {
        longer(format!("SOPC {op:#x} literal"), vec![0x17E << 23 | op << 16 | 6 << 8 | 0xFF, 1]);
    }
    for (encoding, top, ops) in [("VOP3P", 0x33, 0x80), ("VOP3", 0x35, 0x400)] {
        for op in 0..ops {
            let sources = 0xFF | v3 << 9 | v4 << 18;
            longer(format!("{encoding} {op:#x} literal"), vec![top << 26 | op << 16 | 2, sources, 0x3F80_0000]);
        }
    }
    list
}

/// Removes the file when dropped.
struct Removed(PathBuf);

impl Drop for Removed {
    fn drop(&mut self) {
        // Nothing to do if it was never written.
        let _ = std::fs::remove_file(&self.0);
    }
}

fn assemble(dwords: &[u32], object: &Path) {
    let mut source = String::from(".text\n");
    for w in dwords {
        writeln!(source, ".long {w:#010x}").expect("writing to a string");
    }
    let mut child = Command::new("llvm-mc")
        .args(["-triple=amdgcn", "-mcpu=gfx1030", "-filetype=obj", "-o"])
        .arg(object)
        .stdin(Stdio::piped())
        .spawn()
        .expect("llvm-mc on PATH");
    child.stdin.take().expect("piped stdin").write_all(source.as_bytes()).expect("llvm-mc reads its input");
    assert!(child.wait().expect("llvm-mc runs").success(), "llvm-mc failed");
}

/// LLVM's reading of the object: by byte offset, the name (`None` for a
/// dword it does not take as an instruction) and the length in dwords.
fn llvm(object: &Path) -> HashMap<usize, (Option<String>, usize)> {
    let out = Command::new("llvm-objdump")
        .args(["-d", "-z", "--mcpu=gfx1030"])
        .arg(object)
        .output()
        .expect("llvm-objdump on PATH");
    assert!(out.status.success(), "llvm-objdump failed");
    let text = String::from_utf8(out.stdout).expect("llvm-objdump writes UTF-8");
    let mut read = HashMap::new();
    for line in text.lines() {
        // `<tab>v_add_f32_e32 v1, v2, v3   // 000000000000: 06020702`, and after
        // the dwords a branch's target or a warning.
        let Some((instruction, encoding)) = line.split_once("// ") else { continue };
        let Some((offset, rest)) = encoding.split_once(':') else { continue };
        let offset = usize::from_str_radix(offset, 16).expect("an offset in hex");
        let name = instruction.split_whitespace().next().expect("an instruction before the offset");
        let name = (name != ".long" && name != "v_illegal").then(|| our_spelling(name));
        let dword = |t: &&str| t.len() == 8 && t.bytes().all(|b| b.is_ascii_hexdigit());
        read.insert(offset, (name, rest.split_whitespace().take_while(dword).count()));
    }
    read
}

/// LLVM's name without the suffix that says which encoding it is in.
fn our_spelling(name: &str) -> String {
    ["_e64_dpp", "_e32", "_e64", "_dpp", "_sdwa"]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix))
        .unwrap_or(name)
        .to_owned()
}

/// Our reading of a form: the name, if the opcode is in our tables, and the
/// length in dwords; the reason if the decoder refuses it.
fn ours(form: &[u32]) -> Result<(Option<&'static str>, usize), String> {
    // Zero dwords for a length longer than the form's, then an end:
    // `decode` follows the code from offset 0 until one.
    let code: Vec<u8> =
        form.iter().chain(&[0; STRIDE]).chain(&[S_ENDPGM]).flat_map(|w| w.to_le_bytes()).collect();
    let list = decode(&code).map_err(|e| e.to_string())?;
    let first = list.first().expect("an instruction at offset 0");
    Ok((first.name(), first.words.len()))
}

/// How a form LLVM reads as `theirs` differs from our reading of it.
fn difference(form: &[u32], theirs: &str, their_len: usize) -> Option<String> {
    match ours(form) {
        Err(why) => Some(format!("we refuse it ({why}), LLVM reads {theirs}")),
        Ok((None, _)) => Some(format!("not in our tables, LLVM reads {theirs}")),
        Ok((Some(name), _)) if name != theirs => Some(format!("we read {name}, LLVM reads {theirs}")),
        Ok((Some(name), len)) if len != their_len => {
            Some(format!("{name}: {len} dwords for us, {their_len} for LLVM"))
        }
        Ok(_) => None,
    }
}

#[test]
#[ignore = "needs llvm-mc and llvm-objdump (LLVM 18) on PATH"]
fn opcode_names_and_lengths_match_llvm() {
    let candidates = candidates();
    let mut dwords = Vec::new();
    for form in candidates.iter().flat_map(|c| &c.forms) {
        dwords.extend_from_slice(form);
        dwords.resize(dwords.len().next_multiple_of(STRIDE), 0);
    }
    let object = Removed(Path::new(env!("CARGO_TARGET_TMPDIR")).join("llvm_oracle.o"));
    assemble(&dwords, &object.0);
    let llvm = llvm(&object.0);

    let mut differ = Vec::new();
    let mut slot = 0;
    for c in &candidates {
        let mut said = None;
        let mut read_by_llvm = false;
        for form in &c.forms {
            let (theirs, their_len) = llvm.get(&(slot * STRIDE * 4)).expect("LLVM reads an instruction at every form");
            slot += 1;
            if let Some(theirs) = theirs {
                read_by_llvm = true;
                said = said.or_else(|| difference(form, theirs, *their_len));
            }
        }
        if !read_by_llvm
            && c.plain
            && let Ok((Some(name), _)) = ours(&c.forms[0])
        {
            said = Some(format!("we read {name}, LLVM reads no instruction"));
        }
        if let Some(said) = said {
            differ.push(format!("{}: {said}", c.what));
        }
    }
    let known: Vec<&str> = KNOWN.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let new: Vec<&str> = differ.iter().map(String::as_str).filter(|d| !known.contains(d)).collect();
    let gone: Vec<&str> = known.iter().copied().filter(|k| !differ.iter().any(|d| d == k)).collect();
    assert!(
        new.is_empty() && gone.is_empty(),
        "of {} candidates, {} differ from LLVM and are not in known.txt:\n{}\n{} lines of known.txt differ no more:\n{}",
        candidates.len(),
        new.len(),
        new.join("\n"),
        gone.len(),
        gone.join("\n")
    );
}
