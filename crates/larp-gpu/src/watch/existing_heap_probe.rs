//! A probe, not a test of the layer: what the host's D3D12 answers when a
//! heap is opened over memory reserved as the runtime reserves title
//! memory (`ID3D12Device3::OpenExistingHeapFromAddress`,
//! `OpenExistingHeapFromFileMapping`). It prints and asserts nothing; its
//! output is quoted in `docs/fork.md` and the probe taken out again.

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::System::Memory::{
    CreateFileMappingW, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, SEC_COMMIT, SEC_RESERVE, VirtualAlloc,
};

const MEM_WRITE_WATCH: u32 = 0x20_0000;
const MIB: usize = 1 << 20;

fn said(what: &str, heap: &windows::core::Result<ID3D12Heap>) {
    match heap {
        Ok(heap) => {
            // SAFETY: a live heap.
            let d = unsafe { heap.GetDesc() };
            println!(
                "probe: {what}: opened; size {} MiB, alignment {}, heap type {}, CPU page property {}, memory pool {}, flags {:#x}",
                d.SizeInBytes >> 20,
                d.Alignment,
                d.Properties.Type.0,
                d.Properties.CPUPageProperty.0,
                d.Properties.MemoryPoolPreference.0,
                d.Flags.0,
            );
        }
        Err(e) => println!("probe: {what}: refused, {:#x} {}", e.code().0, e.message()),
    }
}

fn buffer(flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: MIB as u64,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    }
}

#[test]
#[ignore]
fn probe_heaps_opened_over_memory_reserved_as_title_memory_is() {
    crate::host::test_adapter();
    let host = crate::host::host().expect("the layer's host device");
    let device: ID3D12Device3 = host.device.cast().expect("ID3D12Device3");
    let mut existing = D3D12_FEATURE_DATA_EXISTING_HEAPS::default();
    // SAFETY: writes `existing` of the given size.
    let asked = unsafe { device.CheckFeatureSupport(D3D12_FEATURE_EXISTING_HEAPS, (&raw mut existing).cast(), size_of_val(&existing) as u32) };
    println!("probe: D3D12_FEATURE_EXISTING_HEAPS: {asked:?}, supported {}", existing.Supported.as_bool());
    // SAFETY: reservations of the probe's own.
    let alloc = |size: usize, commit: usize, kind: u32| unsafe {
        let at = VirtualAlloc(std::ptr::null(), size, MEM_RESERVE | kind, PAGE_READWRITE);
        if commit > 0 {
            VirtualAlloc(at, commit, MEM_COMMIT, PAGE_READWRITE);
        }
        at as usize
    };
    // SAFETY: plain calls on memory of the probe's own.
    unsafe {
        let plain = alloc(4 * MIB, 4 * MIB, 0);
        let from_plain = device.OpenExistingHeapFromAddress::<ID3D12Heap>(plain as *const _);
        said("a 4 MiB reservation committed whole", &from_plain);
        let watched = alloc(4 * MIB, 4 * MIB, MEM_WRITE_WATCH);
        let from_watched = device.OpenExistingHeapFromAddress::<ID3D12Heap>(watched as *const _);
        said("the same with MEM_WRITE_WATCH (the runtime's reservations)", &from_watched);
        said(
            "an address 1 MiB inside it",
            &device.OpenExistingHeapFromAddress::<ID3D12Heap>((alloc(4 * MIB, 4 * MIB, MEM_WRITE_WATCH) + MIB) as *const _),
        );
        said(
            "an 8 MiB reservation with its first 4 MiB committed",
            &device.OpenExistingHeapFromAddress::<ID3D12Heap>(alloc(8 * MIB, 4 * MIB, MEM_WRITE_WATCH) as *const _),
        );
        match host.device.cast::<ID3D12Device13>() {
            Ok(device13) => said(
                "ID3D12Device13::OpenExistingHeapFromAddress1 over 1 MiB, 1 MiB inside a 4 MiB reservation",
                &device13.OpenExistingHeapFromAddress1::<ID3D12Heap>((alloc(4 * MIB, 4 * MIB, MEM_WRITE_WATCH) + MIB) as *const _, MIB),
            ),
            Err(e) => println!("probe: no ID3D12Device13: {e}"),
        }
        for (what, kind) in [("committed", SEC_COMMIT), ("reserved", SEC_RESERVE)] {
            let section =
                CreateFileMappingW(INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE | kind, 0, (4 * MIB) as u32, std::ptr::null());
            said(
                &format!("a 4 MiB pagefile section, {what} (the runtime's physical pages)"),
                &device.OpenExistingHeapFromFileMapping::<ID3D12Heap>(HANDLE(section)),
            );
        }
        // Buffers placed in the heap over the write-watched reservation,
        // by their flags; and where a buffer placed 1 MiB in maps.
        if let Ok(heap) = &from_watched {
            for (what, flags) in [
                ("no flags", D3D12_RESOURCE_FLAG_NONE),
                ("cross-adapter", D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER),
                ("unordered access", D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
                ("cross-adapter and unordered access", D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER | D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
            ] {
                let mut placed: Option<ID3D12Resource> = None;
                let made = device.CreatePlacedResource(heap, MIB as u64, &buffer(flags), D3D12_RESOURCE_STATE_COMMON, None, &mut placed);
                match (made, placed) {
                    (Ok(()), Some(placed)) => {
                        let mut data = std::ptr::null_mut();
                        let mapped = placed.Map(0, None, Some(&mut data));
                        println!(
                            "probe: a 1 MiB buffer placed 1 MiB into it, {what}: made; Map {mapped:?} at {:#x}, the reservation at {watched:#x} (the same bytes: {})",
                            data as usize,
                            data as usize == watched + MIB,
                        );
                    }
                    (made, _) => println!("probe: a 1 MiB buffer placed 1 MiB into it, {what}: refused, {made:?}"),
                }
            }
        }
    }
}
