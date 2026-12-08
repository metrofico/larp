//! The journal and the guards with no title and no card: memory of the
//! test's own, reserved as the runtime reserves title memory (`larp-hle`
//! xmem: write-watched, or a view of a pagefile section), written as a
//! title thread writes it, and asked about as a refresh asks. What they
//! answer is the contract every host copy stands on; the run's counts of
//! it (`crate::runcopies`) are looked at beside.

use std::sync::Mutex;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_ALL_ACCESS, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile,
    PAGE_READWRITE, SEC_COMMIT, UnmapViewOfFile, VirtualAlloc, VirtualFree,
};

use super::*;
use crate::runcopies::{Of, calls, sum};
use crate::vmcalls::Vm;

/// (Not in windows-sys' memory module.)
const MEM_WRITE_WATCH: u32 = 0x20_0000;

/// The journal's asking that stands for a submission is the process's: one
/// test at a time.
static ONE: Mutex<()> = Mutex::new(());

/// The pages of `said` whose last write the asking numbered `asking`
/// found, as offsets from page `first`.
fn found_by(said: &[(usize, u64)], asking: u64, first: usize) -> Vec<usize> {
    said.iter().filter(|&&(_, w)| w == asking).map(|&(p, _)| p - first).collect()
}

/// The asking that last found page `page` written.
fn last_write(said: &[(usize, u64)], page: usize) -> Option<u64> {
    said.iter().find(|&&(p, _)| p == page).map(|&(_, w)| w)
}

#[test]
fn write_watched_memory_is_said_written_once_per_write_and_from_the_journal_under_one_asking() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let len = 16 * PAGE;
    // SAFETY: a reservation of the test's own, committed readable and
    // writable.
    let base = unsafe { VirtualAlloc(std::ptr::null(), len, MEM_RESERVE | MEM_COMMIT | MEM_WRITE_WATCH, PAGE_READWRITE) } as usize;
    assert_ne!(base, 0, "the reservation: {}", std::io::Error::last_os_error());
    let first = base / PAGE;
    let write = |at: usize| unsafe { ((base + at) as *mut u8).write_volatile(1) };
    let (askings, bytes) = (calls(Vm::Watch), sum(Of::AskedBytes));

    // Nothing written yet.
    let (a0, said) = writes(base, base + len).expect("write-watched memory");
    assert_eq!(found_by(&said, a0, first), [0usize; 0]);

    // Two pages written: said once, by the asking after the writes.
    write(3 * PAGE + 1);
    write(8 * PAGE - 1);
    let (a1, said) = writes(base, base + len).expect("write-watched memory");
    assert!(a1 > a0);
    assert_eq!(found_by(&said, a1, first), [3, 7]);
    let (a2, said) = writes(base, base + len).expect("write-watched memory");
    assert_eq!(found_by(&said, a2, first), [0usize; 0]);
    assert_eq!((last_write(&said, first + 3), last_write(&said, first + 7)), (Some(a1), Some(a1)));

    // A submission's one asking over two ranges close together: one call
    // of the kernel's for both, and the journal answers for what lies in
    // it until the asking ends.
    write(9 * PAGE);
    let before = calls(Vm::Watch);
    ask_once(&[(base, base + 4 * PAGE), (base + 8 * PAGE, base + 12 * PAGE)]);
    assert!(kept());
    assert!(calls(Vm::Watch) > before);
    let (standing, said) = asked(base + 8 * PAGE, base + 12 * PAGE).expect("the journal answers inside the asking");
    assert_eq!(found_by(&said, standing, first), [9]);
    assert_eq!(writes(base + 8 * PAGE, base + 12 * PAGE), Some((standing, said)));
    assert_eq!(asked(base + 12 * PAGE, base + 16 * PAGE), None);
    // A write of ours while it stands counts as written after it.
    wrote(base + PAGE + 7, 10);
    let (now, said) = writes(base, base + 4 * PAGE).expect("write-watched memory");
    assert!(now > standing);
    assert_eq!(found_by(&said, now, first), [1]);
    ask_once_end();
    assert!(!kept());
    assert_eq!(asked(base, base + 4 * PAGE), None);
    // What the title wrote under the one asking is the next asking's.
    write(2 * PAGE);
    let (after, said) = writes(base, base + 4 * PAGE).expect("write-watched memory");
    assert_eq!(found_by(&said, after, first), [2]);

    // Counted for the run: the three askings of the whole range, the one
    // asking's call over twelve pages, the last over four.
    assert!(calls(Vm::Watch) - askings >= 5);
    assert!(sum(Of::AskedBytes) - bytes >= (3 * 16 + 12 + 4) as u64 * PAGE as u64);
    // SAFETY: the test's own reservation.
    unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) };
}

#[test]
fn a_view_is_guarded_and_a_write_to_it_is_taken_said_and_counted() {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let len = 4 * PAGE;
    // SAFETY: a pagefile section of the test's own and a view of all of it,
    // as the runtime shows the title's physical pages.
    let (section, base) = unsafe {
        let section = CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE | SEC_COMMIT, 0, len as u32, std::ptr::null());
        assert!(!section.is_null(), "the section: {}", std::io::Error::last_os_error());
        let base = MapViewOfFile(section, FILE_MAP_ALL_ACCESS, 0, 0, len).Value as usize;
        assert_ne!(base, 0, "the view: {}", std::io::Error::last_os_error());
        (section, base)
    };
    let first = base / PAGE;
    // What the title holds, written as a title thread writes it.
    let mut expected: Vec<u8> = (0..len).map(|i| (i * 31 + i / PAGE) as u8).collect();
    // SAFETY: the view, all of it mapped readable and writable.
    unsafe { std::ptr::copy_nonoverlapping(expected.as_ptr(), base as *mut u8, len) };
    let counted = |of: &[Of]| -> Vec<u64> { of.iter().map(|&of| sum(of)).collect() };
    let called = |kinds: &[Vm]| -> Vec<u64> { kinds.iter().map(|&k| calls(k)).collect() };
    let sums = [Of::Guardings, Of::GuardedBytes, Of::Faults, Of::FaultNs, Of::InPlaceBytes, Of::KernelBytes];
    let kinds = [Vm::WatchFailed, Vm::Query, Vm::Protect, Vm::Read];
    let (sums_before, calls_before) = (counted(&sums), called(&kinds));

    // The first asking: not write-watched, a view; all of it is to copy,
    // and it is read-only from here.
    let (g1, said) = writes(base, base + len).expect("a view is guarded");
    assert_eq!(found_by(&said, g1, first), [0, 1, 2, 3]);
    assert_eq!(read_only_why(base, len), 0);
    // Read-only by our hand: read in place, the bytes the title holds.
    let mut in_place = vec![0u8; len];
    assert!(crate::safecopy::read(base as *const u8, in_place.as_mut_ptr(), len));
    assert_eq!(in_place, expected);
    // Nothing written since.
    let (g2, said) = writes(base, base + len).expect("a view is guarded");
    assert_eq!(found_by(&said, g2, first), [0usize; 0]);

    // A title thread's write: taken by the handler, which opens the block;
    // the write is done.
    let at = 2 * PAGE + 5;
    // SAFETY: inside the view.
    unsafe { ((base + at) as *mut u8).write_volatile(0xA5) };
    expected[at] = 0xA5;
    assert_eq!(read_only_why(base + 2 * PAGE, PAGE), 2);
    assert_eq!(read_only_why(base, 2 * PAGE), 0);
    // Not all read-only now: not in place, and the kernel reads the same.
    let mut through_kernel = vec![0u8; len];
    assert!(!crate::safecopy::read(base as *const u8, in_place.as_mut_ptr(), len));
    assert!(crate::host::read_into(base as *const u8, &mut through_kernel));
    assert_eq!(through_kernel, expected);

    // Under Wine a block written this soon after it was guarded rests
    // unguarded for a while ([`hot`]): the asking after that rest guards it.
    if let Some(rest) = hot() {
        std::thread::sleep(rest + std::time::Duration::from_millis(5));
    }
    // The next asking says that block alone, and guards it again.
    let (g3, said) = writes(base, base + len).expect("a view is guarded");
    assert_eq!(found_by(&said, g3, first), [2]);
    assert_eq!(found_by(&said, g1, first), [0, 1, 3]);
    assert_eq!(read_only_why(base, len), 0);
    assert!(crate::safecopy::read(base as *const u8, in_place.as_mut_ptr(), len));
    assert_eq!(in_place, through_kernel);

    // A write of the runtime's, announced: opened with no fault, and said.
    kernel_write_begins(base + 7, 16);
    // SAFETY: inside the view.
    unsafe { std::ptr::write_bytes((base + 7) as *mut u8, 0x5A, 16) };
    kernel_wrote(base + 7, 16);
    expected[7..23].fill(0x5A);
    let (g4, said) = writes(base, base + len).expect("a view is guarded");
    assert_eq!(found_by(&said, g4, first), [0]);
    assert!(crate::safecopy::read(base as *const u8, in_place.as_mut_ptr(), len));
    assert_eq!(in_place, expected);

    // Counted for the run: the four guardings of the whole view; the one
    // fault taken (the announced write made none in this test), timed; the
    // bytes read each way; and the calls: the first asking refused, the
    // question whether it is a view, the protection changes (guarded,
    // opened by the fault, guarded, opened as announced, guarded), the
    // kernel's read.
    let by = |after: Vec<u64>, before: &[u64]| -> Vec<u64> { after.iter().zip(before).map(|(a, b)| a - b).collect() };
    let sums = by(counted(&sums), &sums_before);
    assert!(sums[0] >= 4 && sums[1] >= 4 * len as u64, "guardings {sums:?}");
    assert!(sums[2] >= 1 && sums[3] > 0, "faults {sums:?}");
    assert!(sums[4] >= 3 * len as u64 && sums[5] >= len as u64, "bytes read {sums:?}");
    let calls = by(called(&kinds), &calls_before);
    assert!(calls[0] >= 1 && calls[1] >= 1 && calls[2] >= 5 && calls[3] >= 1, "calls {calls:?}");

    // The view goes, as the runtime tells it: nothing of it is kept.
    title_memory_remapped(base, len);
    assert_eq!(read_only_why(base, len), 3);
    // SAFETY: the test's own view and section.
    unsafe {
        UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: base as *mut _ });
        CloseHandle(section);
    }
}
