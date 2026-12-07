//! The instructions of a SPIR-V module's functions, by opcode ranges of the
//! SPIR-V specification (3.52, "Instructions").

use std::collections::BTreeMap;

#[derive(Default, Clone)]
pub struct Counts {
    pub total: u64,
    pub kinds: BTreeMap<&'static str, u64>,
}

fn kind(op: u32) -> &'static str {
    match op {
        12 => "extended math",
        57 => "function call",
        61 | 63 => "memory load",
        62 => "memory store",
        65..=67 | 70 => "memory address",
        77..=84 => "composite",
        86 | 100 => "image handle",
        87..=94 | 96 | 97 => "image sample",
        95 | 98 => "image fetch",
        99 => "image store",
        101..=107 => "image query",
        124 => "cast bitcast",
        109..=123 => "cast",
        126..=157 | 164..=168 | 194..=205 => "arithmetic",
        169 => "select",
        170..=191 => "compare",
        207..=215 => "derivative",
        224 | 225 => "barrier",
        227..=242 => "memory atomic",
        245 => "phi",
        246 | 247 => "merge",
        248 => "block",
        249 => "branch",
        250 | 251 => "branch conditional",
        252 | 4416 | 5380 => "kill",
        253..=255 => "return",
        333..=366 => "wave",
        4472..=4483 | 6016..=6032 => "ray query",
        _ => "other",
    }
}

/// The functions' instructions in a SPIR-V binary.
pub fn count(bytes: &[u8]) -> Result<Counts, String> {
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
    if words.first() != Some(&0x0723_0203) {
        return Err("not SPIR-V".to_owned());
    }
    let mut counts = Counts::default();
    let (mut at, mut inside) = (5, false);
    while at < words.len() {
        let (len, op) = ((words[at] >> 16) as usize, words[at] & 0xFFFF);
        if len == 0 {
            return Err("an instruction of no words".to_owned());
        }
        match op {
            // OpFunction, OpFunctionEnd
            54 => inside = true,
            56 => inside = false,
            // (a function's parameters are no work)
            55 => {}
            _ if inside => {
                counts.total += 1;
                *counts.kinds.entry(kind(op)).or_default() += 1;
            }
            _ => {}
        }
        at += len;
    }
    Ok(counts)
}
