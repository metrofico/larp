//! `larp pipeline-seed`: writes the seed of this install's pipeline lists
//! (`larp_core::pipeline_seed`), a text file of the keys of the graphics
//! pipelines its draws asked for and of those a quad mask variant was
//! asked of, with the sizes of their blobs. Put beside another install's
//! `larp.exe` as `pipeline-seed.txt`, that install's first start makes and
//! keeps those pipelines, which its own lists do not name yet.
//!
//! Only keys and sizes are written: a key is a hash of the title's shader
//! hashes and graphics state. The list of the title's creations and its
//! stored shaders (`created-pipelines.bin`, `created-shaders.bin`) hold the
//! title's bytes and are not read here; the blobs are the driver's and of
//! no use to another PC.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use larp_core::pipeline_seed::{DRAWN_LIST, FILE, QUADS_LIST, Seed, of_lists, text};

/// The pipeline cache folder to read: `from`, else
/// `LARP_PIPELINE_CACHE_DIR`, else `pipelines` of the cache
/// (`LARP_CACHE_DIR`). (A folder named only in a title's settings file is
/// given with `--from`.)
fn lists_dir(from: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(dir) = from.or_else(|| std::env::var_os("LARP_PIPELINE_CACHE_DIR").filter(|v| !v.is_empty()).map(PathBuf::from)) {
        return Ok(dir);
    }
    Ok(larp_core::Config::load()?.cache_dir.join("pipelines"))
}

/// The seed of the lists in `dir`; a list that is not there has nothing.
fn seed_of(dir: &Path) -> Seed {
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
    of_lists(&read(DRAWN_LIST), &read(QUADS_LIST))
}

pub fn run(from: Option<PathBuf>, out: Option<PathBuf>) -> Result<()> {
    let dir = lists_dir(from)?;
    let seed = seed_of(&dir);
    anyhow::ensure!(
        !seed.drawn.is_empty() || !seed.quads.is_empty(),
        "no pipeline lists in {} ({DRAWN_LIST}, {QUADS_LIST}): play a session first, or name the pipeline cache \
         folder with --from",
        dir.display()
    );
    let out = match out {
        Some(out) => out,
        None => {
            // Beside the `bin` folder, not in it: no install reads it there.
            let exe = std::env::current_exe().context("locating larp.exe")?;
            let bin = exe.parent().unwrap_or_else(|| Path::new("."));
            bin.parent().unwrap_or(bin).join(FILE)
        }
    };
    larp_core::ensure_outside_repo(&out)?;
    std::fs::write(&out, text(&seed)).with_context(|| format!("writing {}", out.display()))?;
    println!(
        "Seed list written: {} ({} pipelines draws asked for, {} with a quad mask variant; keys and blob sizes only).",
        out.display(),
        seed.drawn.len(),
        seed.quads.len()
    );
    if seed.passed_over > 0 {
        println!("{} lines of the lists were not keys and were left out.", seed.passed_over);
    }
    println!("To use it in another install, copy it beside that install's larp.exe as {FILE}.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_of_a_cache_folder_holds_its_lists_keys_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("larp-pipeline-seed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let key = |n: u32| format!("{n:032x}");
        assert_eq!(seed_of(&dir), Seed::default());
        std::fs::write(dir.join(DRAWN_LIST), format!("{} 4096\n{} 0\n", key(2), key(1))).unwrap();
        std::fs::write(dir.join(QUADS_LIST), format!("{}\n", key(2))).unwrap();
        // What a seed must never carry, were it beside the lists.
        std::fs::write(dir.join("created-shaders.bin"), b"VICPSHD1 the title's bytes").unwrap();
        let seed = seed_of(&dir);
        assert_eq!(seed.drawn, [(key(2), 4096), (key(1), 0)]);
        assert_eq!(seed.quads, [key(2)]);
        let written = text(&seed);
        assert_eq!(written, format!("larp-pipeline-seed 1\nd {} 4096\nd {} 0\nq {}\n", key(2), key(1), key(2)));
        assert_eq!(larp_core::pipeline_seed::parse(&written), Some(seed));
        assert_eq!(lists_dir(Some(dir.clone())).unwrap(), dir);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
