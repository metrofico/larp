//! The instructions of a DXIL module's functions, counted from the records
//! `llvm-bcanalyzer -dump` prints of its bitcode. (`llvm-dis` of LLVM 18
//! refuses DXIL's data layout, "i8 must be naturally aligned"; the records
//! are read before anything looks at it.)
//!
//! Operands name values by how far back they were made, so the values are
//! numbered here as LLVM numbers them: globals and functions in the order
//! of their records, the module's constants, a function's parameters, its
//! constants, then each instruction with a result. A call's callee is such
//! an operand: [`count`] refuses a module where one does not land on a
//! function, which is how a record numbered wrongly here shows.

use std::collections::BTreeMap;

#[derive(Default, Clone)]
pub struct Counts {
    /// Every instruction of every function body.
    pub total: u64,
    /// By kind: `binop int`, `cast bitcast`, `phi`, `call bufferLoad`...
    pub kinds: BTreeMap<String, u64>,
    /// Instructions whose result or first operand is an `i64` or a double.
    pub wide: u64,
    pub blocks: u64,
}

#[derive(Clone)]
enum Ty {
    Void,
    Int(u64),
    Float,
    Double,
    Func { ret: usize },
    Pointer(usize),
    Struct(Vec<usize>),
    Other,
}

struct Record<'a> {
    name: &'a str,
    ops: Vec<u64>,
}

enum Line<'a> {
    Open(&'a str),
    Close,
    Record(Record<'a>),
}

fn line(text: &str) -> Option<Line<'_>> {
    let text = text.trim_start();
    if text.starts_with("</") {
        return Some(Line::Close);
    }
    let rest = text.strip_prefix('<')?;
    let end = rest.find([' ', '/', '>'])?;
    let name = &rest[..end];
    let body = &rest[end..];
    // (a block's line has no `/>`)
    if body.contains("NumWords=") && !body.contains("/>") {
        return Some(Line::Open(name));
    }
    let body = &body[..body.find("/>")?];
    let ops = body.split_ascii_whitespace().filter(|t| t.starts_with("op")).filter_map(|t| t.split_once('=')?.1.parse().ok()).collect();
    Some(Line::Record(Record { name, ops }))
}

const BIN: [&str; 13] = ["add", "sub", "mul", "udiv", "sdiv", "urem", "srem", "shl", "lshr", "ashr", "and", "or", "xor"];
const CAST: [&str; 12] = ["trunc", "zext", "sext", "fptoui", "fptosi", "uitofp", "sitofp", "fptrunc", "fpext", "ptrtoint", "inttoptr", "bitcast"];

/// The operations behind `dx.op.unary`, `binary`, `tertiary` and the like,
/// which share a function by signature: DXIL.rst's opcode numbers.
fn dx_opcode(n: i64) -> Option<&'static str> {
    Some(match n {
        6 => "FAbs",
        7 => "Saturate",
        8 => "IsNaN",
        9 => "IsInf",
        10 => "IsFinite",
        11 => "IsNormal",
        12 => "Cos",
        13 => "Sin",
        14 => "Tan",
        15 => "Acos",
        16 => "Asin",
        17 => "Atan",
        21 => "Exp",
        22 => "Frc",
        23 => "Log",
        24 => "Sqrt",
        25 => "Rsqrt",
        26 => "Round_ne",
        27 => "Round_ni",
        28 => "Round_pi",
        29 => "Round_z",
        30 => "Bfrev",
        31 => "Countbits",
        32 => "FirstbitLo",
        33 => "FirstbitHi",
        34 => "FirstbitSHi",
        35 => "FMax",
        36 => "FMin",
        37 => "IMax",
        38 => "IMin",
        39 => "UMax",
        40 => "UMin",
        41 => "IMul",
        42 => "UMul",
        43 => "UDiv",
        44 => "UAddc",
        45 => "USubb",
        46 => "FMad",
        47 => "Fma",
        48 => "IMad",
        49 => "UMad",
        51 => "Ibfe",
        52 => "Ubfe",
        53 => "Bfi",
        83 => "DerivCoarseX",
        84 => "DerivCoarseY",
        85 => "DerivFineX",
        86 => "DerivFineY",
        _ => return None,
    })
}

/// The functions' instructions in `dump`, `llvm-bcanalyzer -dump`'s output
/// for a DXIL module.
pub fn count(dump: &str) -> Result<Counts, String> {
    let mut types: Vec<Ty> = Vec::new();
    // Each value's type (an index into `types`, `usize::MAX` unknown) and,
    // for an integer constant, its value.
    let mut values: Vec<(usize, Option<i64>)> = Vec::new();
    // The functions' value numbers are their place here: globals come
    // first only in a module that has some, so the place is looked up.
    let mut functions: Vec<(usize, usize, bool)> = Vec::new();
    let mut names: BTreeMap<u64, String> = BTreeMap::new();
    let mut stack: Vec<&str> = Vec::new();
    let mut bodies: Vec<Vec<Line>> = Vec::new();
    // How deep in a function's block the line is; 0 outside one.
    let mut inside = 0usize;
    let mut constant_type = usize::MAX;
    for text in dump.lines() {
        let Some(l) = line(text) else { continue };
        // A function's body is kept for after the names are known.
        if inside > 0 {
            match &l {
                Line::Open(_) => inside += 1,
                Line::Close => inside -= 1,
                Line::Record(_) => {}
            }
            if inside > 0 {
                bodies.last_mut().expect("a body was begun").push(l);
            }
            continue;
        }
        match l {
            Line::Open(name) => {
                stack.push(name);
                if name == "FUNCTION_BLOCK" {
                    stack.pop();
                    bodies.push(Vec::new());
                    inside = 1;
                }
            }
            Line::Close => {
                stack.pop();
            }
            Line::Record(r) => match (stack.last().copied(), r.name) {
                (Some("TYPE_BLOCK_ID"), name) => match name {
                    "NUMENTRY" | "STRUCT_NAME" => {}
                    "VOID" => types.push(Ty::Void),
                    "FLOAT" => types.push(Ty::Float),
                    "DOUBLE" => types.push(Ty::Double),
                    "INTEGER" => types.push(Ty::Int(r.ops.first().copied().unwrap_or(0))),
                    "POINTER" => types.push(Ty::Pointer(r.ops.first().copied().unwrap_or(0) as usize)),
                    "FUNCTION" => types.push(Ty::Func { ret: r.ops.get(1).copied().unwrap_or(0) as usize }),
                    "STRUCT_NAMED" | "STRUCT_ANON" => types.push(Ty::Struct(r.ops.iter().skip(1).map(|&t| t as usize).collect())),
                    _ => types.push(Ty::Other),
                },
                (Some("MODULE_BLOCK"), "GLOBALVAR") => values.push((usize::MAX, None)),
                (Some("MODULE_BLOCK"), "FUNCTION") => {
                    let ty = r.ops.first().copied().unwrap_or(0) as usize;
                    functions.push((values.len(), ty, r.ops.get(2) == Some(&0)));
                    values.push((usize::MAX, None));
                }
                (Some("CONSTANTS_BLOCK"), "SETTYPE") => constant_type = r.ops.first().copied().unwrap_or(0) as usize,
                (Some("CONSTANTS_BLOCK"), name) => {
                    let n = r.ops.first().copied().unwrap_or(0);
                    // (the sign is the lowest bit)
                    let value = (name == "INTEGER").then(|| if n & 1 == 0 { (n >> 1) as i64 } else { -((n >> 1) as i64) });
                    values.push((constant_type, value));
                }
                (Some("VALUE_SYMTAB"), "ENTRY") => {
                    let name: String = r.ops.iter().skip(1).map(|&c| c as u8 as char).collect();
                    names.insert(r.ops.first().copied().unwrap_or(u64::MAX), name);
                }
                _ => {}
            },
        }
    }
    let func_ret = |types: &[Ty], ty: usize| match types.get(ty) {
        Some(Ty::Func { ret }) => Some(*ret),
        Some(Ty::Pointer(to)) => match types.get(*to) {
            Some(Ty::Func { ret }) => Some(*ret),
            _ => None,
        },
        _ => None,
    };
    let bool_type = types.iter().position(|t| matches!(t, Ty::Int(1))).unwrap_or(usize::MAX);
    let wide = |types: &[Ty], ty: usize| matches!(types.get(ty), Some(Ty::Int(64) | Ty::Double));
    let float = |types: &[Ty], ty: usize| matches!(types.get(ty), Some(Ty::Float | Ty::Double));
    let module_values = values.len();
    let mut counts = Counts::default();
    let defined: Vec<&(usize, usize, bool)> = functions.iter().filter(|f| f.2).collect();
    if defined.len() != bodies.len() {
        return Err(format!("{} function bodies for {} functions defined", bodies.len(), defined.len()));
    }
    for (body, _) in bodies.iter().zip(&defined) {
        values.truncate(module_values);
        // (the entry points DXIL has take no parameters; a function that
        // does would shift every number, and the callee check below says so)
        let mut depth: Vec<&str> = Vec::new();
        for l in body {
            let r = match l {
                Line::Open(name) => {
                    depth.push(name);
                    continue;
                }
                Line::Close => {
                    depth.pop();
                    continue;
                }
                Line::Record(r) => r,
            };
            match depth.last().copied() {
                Some("CONSTANTS_BLOCK") => {
                    if r.name == "SETTYPE" {
                        constant_type = r.ops.first().copied().unwrap_or(0) as usize;
                    } else {
                        let n = r.ops.first().copied().unwrap_or(0);
                        let value = (r.name == "INTEGER").then(|| if n & 1 == 0 { (n >> 1) as i64 } else { -((n >> 1) as i64) });
                        values.push((constant_type, value));
                    }
                    continue;
                }
                Some(_) => continue,
                None => {}
            }
            if r.name == "DECLAREBLOCKS" {
                counts.blocks += r.ops.first().copied().unwrap_or(0);
                continue;
            }
            if !r.name.starts_with("INST_") && r.name != "UnknownCode38" {
                return Err(format!("a record of a function that is no instruction: {}", r.name));
            }
            let at = values.len() as u64;
            // An operand's value: how far back it was made.
            let back = |n: usize| r.ops.get(n).and_then(|&rel| at.checked_sub(rel)).and_then(|v| values.get(v as usize).copied());
            let type_back = |n: usize| back(n).map_or(usize::MAX, |v| v.0);
            let mut is_wide = false;
            // The kind, and the type of the result if there is one.
            let (kind, result): (String, Option<usize>) = match r.name {
                "INST_BINOP" => {
                    let ty = type_back(0);
                    is_wide = wide(&types, ty);
                    let op = BIN.get(r.ops.get(2).copied().unwrap_or(99) as usize).copied().unwrap_or("?");
                    let class = if float(&types, ty) { "float" } else { "int" };
                    (format!("binop {class} {op}"), Some(ty))
                }
                "INST_CAST" => {
                    let to = r.ops.get(1).copied().unwrap_or(0) as usize;
                    is_wide = wide(&types, to) || wide(&types, type_back(0));
                    let op = CAST.get(r.ops.get(2).copied().unwrap_or(99) as usize).copied().unwrap_or("?");
                    (format!("cast {op}"), Some(to))
                }
                "INST_CMP2" | "INST_CMP" => {
                    let ty = type_back(0);
                    is_wide = wide(&types, ty);
                    (format!("compare {}", if float(&types, ty) { "float" } else { "int" }), Some(bool_type))
                }
                "INST_VSELECT" | "INST_SELECT" => {
                    let ty = type_back(0);
                    is_wide = wide(&types, ty);
                    ("select".to_owned(), Some(ty))
                }
                "INST_PHI" => ("phi".to_owned(), Some(r.ops.first().copied().unwrap_or(0) as usize)),
                "INST_EXTRACTVAL" => {
                    let field = match types.get(type_back(0)) {
                        Some(Ty::Struct(fields)) => fields.get(r.ops.get(1).copied().unwrap_or(0) as usize).copied().unwrap_or(usize::MAX),
                        _ => usize::MAX,
                    };
                    ("extractvalue".to_owned(), Some(field))
                }
                "INST_LOAD" => {
                    let ty = if r.ops.len() >= 4 { r.ops[1] as usize } else { usize::MAX };
                    ("memory load".to_owned(), Some(ty))
                }
                "INST_STORE" | "INST_STORE_OLD" | "INST_STOREATOMIC" => ("memory store".to_owned(), None),
                "INST_GEP" | "INST_GEP_OLD" | "INST_INBOUNDS_GEP_OLD" => ("memory address".to_owned(), Some(usize::MAX)),
                "INST_ALLOCA" => ("memory alloca".to_owned(), Some(usize::MAX)),
                "INST_BR" => (if r.ops.len() >= 3 { "branch conditional" } else { "branch" }.to_owned(), None),
                "INST_SWITCH" => ("branch switch".to_owned(), None),
                "INST_RET" => ("return".to_owned(), None),
                "INST_UNREACHABLE" => ("unreachable".to_owned(), None),
                "INST_CALL" => {
                    let ret = func_ret(&types, r.ops.get(2).copied().unwrap_or(0) as usize).ok_or("a call without a function type")?;
                    let callee = r.ops.get(3).and_then(|&rel| at.checked_sub(rel)).ok_or("a call without a callee")?;
                    let place = functions.iter().position(|f| f.0 as u64 == callee).ok_or_else(|| format!("a call's callee is value {callee}, no function: the values are numbered wrongly"))?;
                    let name = names.get(&(functions[place].0 as u64)).map_or("?", String::as_str);
                    let mut kind = name.strip_prefix("dx.op.").map_or_else(|| name.to_owned(), |op| op.split('.').next().unwrap_or(op).to_owned());
                    is_wide = name.ends_with(".i64") || name.ends_with(".f64");
                    if matches!(kind.as_str(), "unary" | "binary" | "tertiary" | "quaternary" | "unaryBits" | "binaryWithCarryOrBorrow" | "binaryWithTwoOuts" | "isSpecialFloat") {
                        let opcode = back(4).and_then(|v| v.1);
                        kind = match opcode.and_then(dx_opcode) {
                            Some(op) => op.to_owned(),
                            None => format!("{kind} #{}", opcode.unwrap_or(-1)),
                        };
                    }
                    (format!("call {kind}"), (!matches!(types.get(ret), Some(Ty::Void))).then_some(ret))
                }
                // (LLVM 18 has no name for code 38, the `atomicrmw` of the
                // LLVM 3.7 that DXIL is)
                name if name.starts_with("INST_ATOMICRMW") || name.starts_with("INST_CMPXCHG") || name == "INST_LOADATOMIC" || name == "UnknownCode38" => {
                    ("memory atomic".to_owned(), Some(usize::MAX))
                }
                name => return Err(format!("an instruction not known here: {name}")),
            };
            counts.total += 1;
            counts.wide += u64::from(is_wide);
            *counts.kinds.entry(kind).or_default() += 1;
            if let Some(ty) = result {
                values.push((ty, None));
            }
        }
    }
    Ok(counts)
}
