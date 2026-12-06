//! The seed of an install's pipeline lists: the keys of the graphics
//! pipelines the draws of some install's runs asked for, and of those a
//! quad mask variant was asked of, in one text file that can be carried to
//! another install (`larp pipeline-seed` writes it, `larp-gpu`'s
//! `pipeline::created` reads it at the start), and one such file is built
//! into the executable ([`built_in`]).
//!
//! An install's own lists (`drawn-pipelines.txt`, `quad-pipelines.txt` in
//! its pipeline cache) start empty, and every first draw of its first run
//! makes its pipeline on the title's thread (one first run: 39.9 s of
//! frames of half a second or more). A key is 32 hex digits of a hash of
//! the title's shader container hashes and graphics state: the same on
//! every PC, and nothing of the title's is in it. A blob's size is the
//! writer's driver's; the reader takes it as an estimate.
//!
//! The file: [`HEAD`] on its first line, then a line each, `d <key>
//! <bytes of its blob>` in the order the writer's draws asked (the last
//! run's first) and `q <key>`. A reader takes nothing from a file whose
//! first line is another, passes over every line that is not one of the
//! two, and takes [`MOST`] lines of each kind at most.

/// The file's name beside the executable.
pub const FILE: &str = "pipeline-seed.txt";
/// An install's own lists in its pipeline cache, as `larp-gpu` names them.
pub const DRAWN_LIST: &str = "drawn-pipelines.txt";
pub const QUADS_LIST: &str = "quad-pipelines.txt";
/// The first line: the name and the format's version.
pub const HEAD: &str = "larp-pipeline-seed 1";
/// The most lines of each kind a reader takes (an install's own list of
/// drawn pipelines holds as many at most).
pub const MOST: usize = 1 << 15;
/// The most bytes of a file a reader takes: [`MOST`] lines of each kind
/// are under 3 MB.
pub const BYTES_MOST: u64 = 4 << 20;

/// The seed this build carries (`crates/larp-core/seed/pipeline-seed.txt`,
/// written by `larp pipeline-seed` from the lists of an install that was
/// played): what a start reads where no file is beside the executable and
/// `LARP_PIPELINE_SEED` names none, so that an install with no runs of its
/// own starts with what the draws of that other install asked for. Keys
/// and sizes only, as any seed: nothing of the title's.
const BUILT_IN: &str = include_str!("../seed/pipeline-seed.txt");

/// [`BUILT_IN`]'s seed; `None` if it names nothing.
pub fn built_in() -> Option<Seed> {
    parse(BUILT_IN).filter(|seed| !seed.drawn.is_empty() || !seed.quads.is_empty())
}

/// What a seed holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Seed {
    /// The pipelines draws asked for, each with its blob's bytes where it
    /// was written (0: not known), in the order asked.
    pub drawn: Vec<(String, u64)>,
    /// The pipelines a quad mask variant was asked of.
    pub quads: Vec<String>,
    /// Lines of the file that were neither, or past [`MOST`].
    pub passed_over: usize,
}

/// Whether `key` is one of a pipeline: 32 lowercase hex digits.
pub fn is_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// The seed of a file's text; `None` if its first line is not [`HEAD`].
/// A key is taken once, where it first stands.
pub fn parse(text: &str) -> Option<Seed> {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some(HEAD) {
        return None;
    }
    let mut seed = Seed::default();
    let mut seen = [std::collections::HashSet::new(), std::collections::HashSet::new()];
    for line in lines {
        let mut words = line.split(' ');
        let taken = match (words.next(), words.next(), words.next(), words.next()) {
            (Some("d"), Some(key), Some(bytes), None) if is_key(key) && seed.drawn.len() < MOST => {
                bytes.parse().ok().filter(|_| seen[0].insert(key)).map(|bytes| seed.drawn.push((key.to_owned(), bytes)))
            }
            (Some("q"), Some(key), None, None) if is_key(key) && seed.quads.len() < MOST => {
                seen[1].insert(key).then(|| seed.quads.push(key.to_owned()))
            }
            _ => None,
        };
        seed.passed_over += usize::from(taken.is_none() && !line.is_empty());
    }
    Some(seed)
}

/// The seed of an install's own lists, from their texts: the lines of
/// [`DRAWN_LIST`] (`<key> <bytes>`) in their order and those of
/// [`QUADS_LIST`] (`<key>`) sorted. Only keys and sizes are taken: a line
/// that is anything else is passed over.
pub fn of_lists(drawn: &str, quads: &str) -> Seed {
    let mut text = format!("{HEAD}\n");
    for line in drawn.lines() {
        text.push_str(&format!("d {line}\n"));
    }
    let mut quads: Vec<&str> = quads.lines().collect();
    quads.sort_unstable();
    for line in quads {
        text.push_str(&format!("q {line}\n"));
    }
    parse(&text).unwrap_or_default()
}

/// The file's text for `seed`: what [`parse`] reads back.
pub fn text(seed: &Seed) -> String {
    let mut text = format!("{HEAD}\n");
    for (key, bytes) in seed.drawn.iter().filter(|(key, _)| is_key(key)).take(MOST) {
        text.push_str(&format!("d {key} {bytes}\n"));
    }
    for key in seed.quads.iter().filter(|key| is_key(key)).take(MOST) {
        text.push_str(&format!("q {key}\n"));
    }
    text
}

/// What `LARP_PIPELINE_SEED` asks for: `None` to read no seed (`0`,
/// `off`, `none`), else the file to read, [`FILE`] in `beside` (the
/// executable's folder) unless the variable names another.
pub fn file(env: Option<&std::ffi::OsStr>, beside: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    match env.filter(|v| !v.is_empty()) {
        Some(v) if v.to_str().is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "none")) => {
            None
        }
        Some(named) => Some(named.into()),
        None => beside.map(|dir| dir.join(FILE)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u32) -> String {
        format!("{n:032x}")
    }

    /// What is committed as the build's seed is a seed and nothing else:
    /// its first line, then only keys with sizes and keys, none twice and
    /// none past what a reader takes.
    #[test]
    fn the_built_in_seed_is_a_seed_with_no_line_passed_over() {
        let seed = parse(BUILT_IN).expect("the built-in seed's first line");
        assert_eq!(seed.passed_over, 0);
        assert_eq!(text(&seed), BUILT_IN.replace("\r\n", "\n"));
        assert!(BUILT_IN.len() as u64 <= BYTES_MOST);
        assert_eq!(built_in().is_some(), BUILT_IN.lines().count() > 1);
    }

    #[test]
    fn a_seed_written_from_an_installs_lists_reads_back_the_same() {
        let drawn = format!("{} 300\n{} 0\n{} 123456\n", key(3), key(1), key(2));
        let quads = format!("{}\n{}\n", key(9), key(1));
        let seed = of_lists(&drawn, &quads);
        assert_eq!(seed.drawn, [(key(3), 300), (key(1), 0), (key(2), 123_456)]);
        assert_eq!(seed.quads, [key(1), key(9)]);
        assert_eq!(seed.passed_over, 0);
        let written = text(&seed);
        assert_eq!(parse(&written), Some(seed));
        // Nothing but the first line, keys and sizes.
        assert!(written.lines().skip(1).all(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["d", k, bytes] => is_key(k) && bytes.bytes().all(|b| b.is_ascii_digit()),
                ["q", k] => is_key(k),
                _ => false,
            }
        }));
    }

    #[test]
    fn what_is_not_a_key_or_a_size_in_an_installs_lists_is_not_written() {
        let drawn = format!("{} 10\nC:\\Users\\someone\\file 3\n{} not-a-size\n{} 7 extra\n", key(1), key(2), key(3));
        let quads = format!("{}\n../../elsewhere\n{}\n", key(4), key(4).to_uppercase());
        let seed = of_lists(&drawn, &quads);
        assert_eq!(seed.drawn, [(key(1), 10)]);
        assert_eq!(seed.quads, [key(4)]);
        assert_eq!(seed.passed_over, 5);
        assert!(!text(&seed).contains("someone") && !text(&seed).contains("elsewhere"));
    }

    #[test]
    fn a_file_of_another_first_line_gives_nothing() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("\n"), None);
        assert_eq!(parse(&format!("larp-pipeline-seed 2\nd {} 1\n", key(1))), None);
        assert_eq!(parse(&format!("d {} 1\n", key(1))), None);
        assert_eq!(parse("VICPSOS1\0\0\0\0binary"), None);
        // (A file written on Windows by hand: its line ends are passed.)
        let seed = parse(&format!("{HEAD}\r\nq {}\r\n", key(1))).unwrap();
        assert_eq!(seed.quads, [key(1)]);
    }

    #[test]
    fn garbage_lines_are_passed_over_and_a_key_is_taken_once() {
        let text = format!(
            "{HEAD}\nd {a} 5\nd {a} 6\nq {a}\nq {a}\nd {b}\nq {b} 4\nd {b} -1\nd {b} 99999999999999999999999\n\
             x {b} 1\nd  {b} 1\n d {b} 1\nd {short} 1\nd {b} 0x10\n\0\0\0\n\nd {b} 8\n",
            a = key(1),
            b = key(2),
            short = &key(3)[1..],
        );
        let seed = parse(&text).unwrap();
        assert_eq!(seed.drawn, [(key(1), 5), (key(2), 8)]);
        assert_eq!(seed.quads, [key(1)]);
        assert_eq!(seed.passed_over, 12);
    }

    #[test]
    fn a_huge_file_gives_the_most_lines_of_each_kind_and_no_more() {
        let mut text = format!("{HEAD}\n");
        for n in 0..(MOST as u32 + 1000) {
            text.push_str(&format!("d {} {}\nq {}\n", key(n), u64::MAX, key(n)));
        }
        let seed = parse(&text).unwrap();
        assert_eq!((seed.drawn.len(), seed.quads.len()), (MOST, MOST));
        assert_eq!(seed.passed_over, 2000);
        assert_eq!(seed.drawn[MOST - 1], (key(MOST as u32 - 1), u64::MAX));
        // What the reader takes of a file is within its bound in bytes.
        assert!(super::text(&seed).len() as u64 <= BYTES_MOST);
    }

    #[test]
    fn the_variable_names_another_file_or_none() {
        use std::ffi::OsStr;
        use std::path::{Path, PathBuf};
        let beside = Path::new("bin");
        assert_eq!(file(None, Some(beside)), Some(beside.join(FILE)));
        assert_eq!(file(Some(OsStr::new("")), Some(beside)), Some(beside.join(FILE)));
        assert_eq!(file(None, None), None);
        for off in ["0", " off ", "NONE"] {
            assert_eq!(file(Some(OsStr::new(off)), Some(beside)), None);
        }
        assert_eq!(file(Some(OsStr::new("d/seed.txt")), Some(beside)), Some(PathBuf::from("d/seed.txt")));
    }
}
