//! For the test of texture uploads detiled on the card (`crate::texevents`
//! `card_tests`): a drain sent as a submission's own, and a texture's
//! bytes read back.

use super::*;

/// Waits until the graphics queue has run what was sent to it.
fn wait(host: &Host) {
    // SAFETY: our device and queue; a null event waits in the call.
    unsafe {
        let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("a fence");
        host.queues[crate::queues::GRAPHICS].Signal(&fence, 1).expect("signal the fence");
        fence.SetEventOnCompletion(1, windows::Win32::Foundation::HANDLE::default()).expect("wait for the fence");
    }
}

/// Sends `drained` as the drain of a submission with no lists, and
/// finishes that submission: what the drain retired lives until the card
/// has run its list, as in a run.
pub(crate) fn drain(host: &Host, drained: crate::texevents::Drained) {
    let number = STARTED.fetch_add(1, Ordering::AcqRel) + 1;
    host.texture_drain(number, drained);
    wait(host);
    FINISHED.store(number, Ordering::Release);
    bury(number);
}

/// The bytes of `texture`'s subresources `copies`, each at its footprint,
/// in a buffer of `total` bytes; the texture is in `state` and stays.
pub(crate) fn read_back(
    host: &Host,
    texture: &ID3D12Resource,
    state: D3D12_RESOURCE_STATES,
    copies: &[(u32, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)],
    total: u64,
) -> Vec<u8> {
    let buffer = host.read_back_buffer(Pool::Diagnostics, total).expect("a read-back buffer");
    let (lease, list) = host.small_list().expect("a list");
    // SAFETY: an open list; a live texture and buffer; footprints inside
    // the buffer; the mapping is read after the card has written it.
    unsafe {
        list.ResourceBarrier(&[transition(texture, state, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        for &(subresource, footprint) in copies {
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: subresource },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
            };
            list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        }
        list.ResourceBarrier(&[transition(texture, D3D12_RESOURCE_STATE_COPY_SOURCE, state)]);
        list.Close().expect("close the list");
        host.queues[crate::queues::GRAPHICS].ExecuteCommandLists(&[Some(list.cast().expect("a command list"))]);
        wait(host);
        keep_small(FINISHED.load(Ordering::Acquire), (lease, list), Vec::new());
        let mut data = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut data)).expect("map the read-back buffer");
        let bytes = std::slice::from_raw_parts(data.cast::<u8>(), total as usize).to_vec();
        buffer.Unmap(0, None);
        bytes
    }
}
