//! `larp vulkan-probe`: what the Vulkan the process can reach offers of what
//! a Vulkan host path of the layer would need (`docs/vulkan.md`). It draws
//! nothing and changes nothing of the layer.
//!
//! It opens the system's Vulkan loader (`vulkan-1.dll`: the vendor's driver
//! on Windows, winevulkan under Wine and Proton), and for each card says its
//! driver, the extensions and features of the inventory in `docs/vulkan.md`,
//! its limits, memory heaps and queue families; then makes a device on it
//! with what it has of those, asks that device whether binding arrays the
//! size of the title's descriptor heap are supported, and signals and waits
//! on a timeline semaphore (what a fence would be).
//!
//! Unless `--no-d3d12` is given, a D3D12 device is made first and kept
//! until the end, as the layer's host device is while the title runs: the
//! question is whether the two live side by side in one process (under
//! Proton the D3D12 device is vkd3d-proton's, itself on Vulkan). After the
//! Vulkan devices are gone the D3D12 device is asked whether it was removed
//! and signals a fence through a queue. It is also asked for vkd3d-proton's
//! interop interfaces (`include/vkd3d_device_vkd3d_ext.idl` of
//! vkd3d-proton), which hand out the Vulkan device under it.

use std::ffi::{CStr, c_char, c_void};

use anyhow::{Context, Result, anyhow};
use ash::vk;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::{
    D3D12_COMMAND_QUEUE_DESC, D3D12_FENCE_FLAG_NONE, D3D12CreateDevice, ID3D12CommandQueue, ID3D12Device,
    ID3D12Fence,
};
use windows::core::{GUID, IUnknown, Interface};
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress, LoadLibraryA};

/// The loader, open until dropped.
struct Loader(HMODULE);

impl Loader {
    fn open() -> Result<(Loader, ash::Entry)> {
        // SAFETY: loads a system library by name and looks one export up.
        unsafe {
            let module = LoadLibraryA(c"vulkan-1.dll".as_ptr().cast());
            if module.is_null() {
                return Err(anyhow!(
                    "vulkan-1.dll does not load ({}): no Vulkan loader is installed",
                    std::io::Error::last_os_error()
                ));
            }
            let loader = Loader(module);
            let entry = GetProcAddress(module, c"vkGetInstanceProcAddr".as_ptr().cast())
                .context("vulkan-1.dll has no vkGetInstanceProcAddr")?;
            // SAFETY: the export is the loader's `vkGetInstanceProcAddr`,
            // of that signature.
            let get_instance_proc_addr: vk::PFN_vkGetInstanceProcAddr = std::mem::transmute(entry);
            Ok((loader, ash::Entry::from_static_fn(ash::StaticFn { get_instance_proc_addr })))
        }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        // SAFETY: the module `open` loaded; every instance made through it
        // is destroyed before the loader goes.
        unsafe { FreeLibrary(self.0) };
    }
}

/// An instance, destroyed when dropped.
struct Instance(ash::Instance);

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: every device of the instance is destroyed by then.
        unsafe { self.0.destroy_instance(None) };
    }
}

/// A device, destroyed when dropped.
struct Device(ash::Device);

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: nothing of the device is left: its one semaphore is
        // destroyed where it was made.
        unsafe { self.0.destroy_device(None) };
    }
}

/// Instance extensions said, and enabled where there: a window's surface
/// and the colour spaces of an HDR swap chain.
const INSTANCE_EXTENSIONS: &[&CStr] = &[
    c"VK_KHR_surface",
    c"VK_KHR_win32_surface",
    c"VK_KHR_get_surface_capabilities2",
    c"VK_EXT_surface_maintenance1",
    c"VK_EXT_swapchain_colorspace",
    c"VK_EXT_debug_utils",
];

/// A device extension of the inventory: its name, whether the probe's
/// device is made with it, and what of the layer it would stand for.
struct Wanted(&'static CStr, bool, &'static str);

const DEVICE_EXTENSIONS: &[Wanted] = &[
    Wanted(c"VK_KHR_swapchain", true, "the swap chain"),
    Wanted(c"VK_EXT_swapchain_maintenance1", false, "the swap chain: present modes changed without making it anew"),
    Wanted(c"VK_EXT_hdr_metadata", false, "HDR output"),
    Wanted(c"VK_KHR_present_id", false, "frame pacing"),
    Wanted(c"VK_KHR_present_wait", false, "frame pacing"),
    Wanted(c"VK_EXT_descriptor_buffer", true, "descriptor heaps as memory the layer writes"),
    Wanted(c"VK_EXT_mutable_descriptor_type", true, "one heap slot for any view type"),
    Wanted(c"VK_KHR_push_descriptor", true, "root descriptors"),
    Wanted(c"VK_EXT_robustness2", true, "null descriptors"),
    Wanted(c"VK_KHR_acceleration_structure", true, "ray tracing structures"),
    Wanted(c"VK_KHR_deferred_host_operations", true, "required by VK_KHR_acceleration_structure"),
    Wanted(c"VK_KHR_ray_query", true, "inline ray queries"),
    Wanted(c"VK_KHR_ray_tracing_maintenance1", false, "ray tracing: sizes and copies"),
    Wanted(c"VK_EXT_mesh_shader", true, "mesh shaders"),
    Wanted(c"VK_KHR_fragment_shading_rate", true, "variable rate shading"),
    Wanted(c"VK_EXT_depth_clip_enable", true, "DepthClipEnable"),
    Wanted(c"VK_EXT_depth_bias_control", false, "depth bias as D3D12 scales it"),
    Wanted(c"VK_EXT_custom_border_color", true, "sampler border colours"),
    Wanted(c"VK_EXT_conservative_rasterization", true, "conservative rasterization"),
    Wanted(c"VK_EXT_sample_locations", false, "programmable sample positions"),
    Wanted(c"VK_EXT_shader_stencil_export", false, "stencil reference written by a pixel shader"),
    Wanted(c"VK_EXT_extended_dynamic_state", false, "fewer pipelines by state (core in 1.3)"),
    Wanted(c"VK_EXT_extended_dynamic_state2", false, "fewer pipelines by state"),
    Wanted(c"VK_EXT_extended_dynamic_state3", false, "fewer pipelines by state"),
    Wanted(c"VK_EXT_vertex_input_dynamic_state", false, "fewer pipelines by vertex layout"),
    Wanted(c"VK_EXT_graphics_pipeline_library", true, "pipelines linked from parts compiled ahead"),
    Wanted(c"VK_EXT_shader_object", false, "shaders compiled without pipelines"),
    Wanted(c"VK_KHR_maintenance5", true, "pipelines from SPIR-V with no shader module; required by pipeline binaries"),
    Wanted(c"VK_KHR_maintenance6", false, "binding calls"),
    Wanted(c"VK_KHR_pipeline_binary", true, "pipeline blobs kept by the layer (GetCachedBlob)"),
    Wanted(c"VK_EXT_pipeline_creation_cache_control", false, "asking whether a pipeline would compile (core in 1.3)"),
    Wanted(c"VK_EXT_shader_module_identifier", false, "pipelines from a cache with no SPIR-V"),
    Wanted(c"VK_EXT_memory_budget", true, "the card memory budget (QueryVideoMemoryInfo)"),
    Wanted(c"VK_EXT_memory_priority", false, "memory priorities"),
    Wanted(c"VK_EXT_pageable_device_local_memory", false, "memory priorities"),
    Wanted(c"VK_EXT_external_memory_host", true, "card buffers over the title's own memory"),
    Wanted(c"VK_KHR_external_memory_win32", true, "textures shared with a D3D12 device"),
    Wanted(c"VK_KHR_external_semaphore_win32", true, "fences shared with a D3D12 device"),
    Wanted(c"VK_KHR_win32_keyed_mutex", false, "textures shared with a D3D12 device"),
    Wanted(c"VK_KHR_calibrated_timestamps", false, "the card's clock against the processor's"),
    Wanted(c"VK_EXT_calibrated_timestamps", false, "the card's clock against the processor's"),
    Wanted(c"VK_KHR_shader_maximal_reconvergence", false, "wave operations after branches as HLSL has them"),
    Wanted(c"VK_KHR_shader_quad_control", false, "quad derivatives"),
    Wanted(c"VK_KHR_shader_subgroup_rotate", false, "wave operations"),
    Wanted(c"VK_EXT_shader_image_atomic_int64", false, "64-bit image atomics"),
    Wanted(c"VK_EXT_fragment_shader_interlock", false, "rasterizer ordered views"),
    Wanted(c"VK_KHR_draw_indirect_count", false, "ExecuteIndirect with a count buffer (core in 1.2)"),
    Wanted(c"VK_EXT_device_generated_commands", false, "ExecuteIndirect with state in its arguments"),
    Wanted(c"VK_EXT_multi_draw", false, "many draws in one call"),
    Wanted(c"VK_EXT_device_fault", false, "what a lost device was doing"),
    Wanted(c"VK_EXT_device_address_binding_report", false, "what a lost device was doing"),
    Wanted(c"VK_KHR_unified_image_layouts", false, "textures with no layout changes"),
    Wanted(c"VK_EXT_attachment_feedback_loop_layout", false, "a target read while drawn to"),
    Wanted(c"VK_KHR_video_decode_queue", false, "video"),
    Wanted(c"VK_NV_low_latency2", false, "Reflex"),
    Wanted(c"VK_AMD_anti_lag", false, "Anti-Lag"),
    Wanted(c"VK_NVX_binary_import", false, "DLSS"),
    Wanted(c"VK_NVX_image_view_handle", false, "DLSS"),
    Wanted(c"VK_NV_optical_flow", false, "DLSS frame generation"),
];

fn text(name: Result<&CStr, std::ffi::FromBytesUntilNulError>) -> String {
    name.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn version(v: u32) -> String {
    format!("{}.{}.{}", vk::api_version_major(v), vk::api_version_minor(v), vk::api_version_patch(v))
}

fn yes(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

fn mib(bytes: u64) -> u64 {
    bytes >> 20
}

/// Says the named fields of a features structure, `yes` or `no` each.
macro_rules! features {
    ($title:expr, $of:expr, [$($field:ident),* $(,)?]) => {
        println!("    {}:", $title);
        $( println!("      {} {}", stringify!($field), yes($of.$field != 0)); )*
    };
}

/// Says the named fields of a properties structure with their values.
macro_rules! values {
    ($title:expr, $of:expr, [$($field:ident),* $(,)?]) => {
        println!("    {}:", $title);
        $( println!("      {} {:?}", stringify!($field), $of.$field); )*
    };
}

/// The D3D12 device made before any Vulkan one, with what it is.
struct D3d12 {
    device: ID3D12Device,
}

/// vkd3d-proton's interfaces on its D3D12 device
/// (`include/vkd3d_device_vkd3d_ext.idl`).
const INTEROP: &[(&str, u128)] = &[
    ("ID3D12DeviceExt (GetVulkanHandles)", 0x11ea7a1a_0f6a_49bf_b612_3e30f8e201dd),
    ("ID3D12DXVKInteropDevice (GetVulkanHandles, GetVulkanResourceInfo, LockCommandQueue)", 0x39da4e09_bd1c_4198_9fae_86bbe3be41fd),
    ("ID3D12DXVKInteropDevice1 (BeginVkCommandBufferInterop)", 0x902d8115_59eb_4406_9518_fe00f991ee65),
    ("ID3D12DXVKInteropDevice2 (LockVulkanQueue)", 0x90ecf26e_b212_43f5_b62a_825ad7b1385e),
    ("ID3D12DXVKInteropDevice3 (GetVulkanHeapInfo)", 0x22a70184_a6a4_4c24_bf97_7d6df9f12d8a),
];

impl D3d12 {
    fn make() -> Option<D3d12> {
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: the call writes the device it makes on the default adapter.
        let made = unsafe { D3D12CreateDevice(None::<&IUnknown>, D3D_FEATURE_LEVEL_12_0, &mut device) };
        match (made, device) {
            (Ok(()), Some(device)) => {
                println!("D3D12 device: made first, on the default adapter, and kept while the Vulkan devices are made");
                for &(name, iid) in INTEROP {
                    let iid = GUID::from_u128(iid);
                    let mut object: *mut c_void = std::ptr::null_mut();
                    // SAFETY: QueryInterface writes an interface pointer or null.
                    let found = unsafe { device.query(&iid, &mut object) }.is_ok() && !object.is_null();
                    if found {
                        // SAFETY: the reference QueryInterface gave is given back.
                        drop(unsafe { IUnknown::from_raw(object) });
                    }
                    println!("  vkd3d-proton interface {name}: {}", yes(found));
                }
                Some(D3d12 { device })
            }
            (Err(e), _) => {
                println!("D3D12 device: not made ({e}); the Vulkan part runs without it");
                None
            }
            (Ok(()), None) => {
                println!("D3D12 device: the call gave none; the Vulkan part runs without it");
                None
            }
        }
    }

    /// After the Vulkan devices: whether this device was removed, and a
    /// fence signalled through a queue of it and waited for.
    fn still_works(&self) -> Result<()> {
        // SAFETY: plain calls on a live device; the fence and the queue are
        // released when they go out of scope, after the wait.
        unsafe {
            self.device
                .GetDeviceRemovedReason()
                .context("the D3D12 device was removed while the Vulkan devices lived")?;
            let queue: ID3D12CommandQueue = self.device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC::default())?;
            let fence: ID3D12Fence = self.device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            queue.Signal(&fence, 1)?;
            // A null event: the call returns once the fence has the value.
            fence.SetEventOnCompletion(1, windows::Win32::Foundation::HANDLE::default())?;
            anyhow::ensure!(fence.GetCompletedValue() == 1, "the D3D12 fence did not reach its value");
        }
        Ok(())
    }
}

/// Whether ntdll is Wine's, and its version.
fn wine() -> Option<String> {
    // SAFETY: lookups in ntdll, always loaded; `wine_get_version` takes
    // nothing and returns a static string.
    unsafe {
        let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
        let get = GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast())?;
        let get: unsafe extern "C" fn() -> *const c_char = std::mem::transmute(get);
        Some(CStr::from_ptr(get()).to_string_lossy().into_owned())
    }
}

pub fn run(no_d3d12: bool) -> Result<()> {
    println!("larp vulkan-probe {}", env!("CARGO_PKG_VERSION"));
    match wine() {
        Some(v) => println!("system: Wine {v} (vulkan-1.dll is Wine's, over the host's driver)"),
        None => println!("system: Windows (vulkan-1.dll is the system's loader, over the vendor's driver)"),
    }
    let d3d12 = if no_d3d12 { None } else { D3d12::make() };

    let (_loader, entry) = Loader::open()?;
    // SAFETY: the entry is the loader's; each call below is given
    // structures that live through it.
    let loader_version = unsafe { entry.try_enumerate_instance_version() }?.unwrap_or(vk::API_VERSION_1_0);
    println!("Vulkan loader: instance version {}", version(loader_version));
    // SAFETY: as above.
    let present = unsafe { entry.enumerate_instance_extension_properties(None) }?;
    let has = |name: &CStr| present.iter().any(|e| e.extension_name_as_c_str() == Ok(name));
    println!("instance extensions ({} in all):", present.len());
    for name in INSTANCE_EXTENSIONS {
        println!("  {} {}", name.to_string_lossy(), yes(has(name)));
    }
    anyhow::ensure!(
        loader_version >= vk::API_VERSION_1_3,
        "the loader is below Vulkan 1.3, which the inventory of docs/vulkan.md starts from"
    );
    let enabled: Vec<*const c_char> = INSTANCE_EXTENSIONS.iter().filter(|n| has(n)).map(|n| n.as_ptr()).collect();
    let app = vk::ApplicationInfo::default().application_name(c"larp vulkan-probe").api_version(vk::API_VERSION_1_3);
    let info = vk::InstanceCreateInfo::default().application_info(&app).enabled_extension_names(&enabled);
    // SAFETY: `info` and what it points to live through the call.
    let instance = Instance(unsafe { entry.create_instance(&info, None) }.context("vkCreateInstance")?);
    println!("instance: made for Vulkan 1.3 with the extensions above that are there");

    // SAFETY: a live instance.
    let cards = unsafe { instance.0.enumerate_physical_devices() }?;
    println!("physical devices: {}", cards.len());
    let mut failed = 0;
    for (index, &card) in cards.iter().enumerate() {
        if let Err(e) = probe(&instance.0, index, card) {
            println!("  FAILED: {e:#}");
            failed += 1;
        }
    }
    drop(instance);

    if let Some(d3d12) = &d3d12 {
        match d3d12.still_works() {
            Ok(()) => println!(
                "D3D12 device: not removed after the Vulkan devices were made and destroyed beside it, and a fence \
                 signalled through a queue of it was reached"
            ),
            Err(e) => {
                println!("D3D12 device: FAILED after the Vulkan devices: {e:#}");
                failed += 1;
            }
        }
    }
    anyhow::ensure!(failed == 0, "{failed} part(s) of the probe failed");
    println!("vulkan-probe: done");
    Ok(())
}

/// Says one card and makes a device on it.
fn probe(instance: &ash::Instance, index: usize, card: vk::PhysicalDevice) -> Result<()> {
    // SAFETY (the whole function): `instance` and `card` are live; every
    // structure given to a call lives through it, and a chained structure
    // is read only after the head of its chain is no longer used.
    let core = unsafe { instance.get_physical_device_properties(card) };
    println!();
    println!(
        "device {index}: {} (vendor {:#06x}, device {:#06x}, {:?})",
        text(core.device_name_as_c_str()),
        core.vendor_id,
        core.device_id,
        core.device_type
    );
    println!("  Vulkan {} (driver version {:#x})", version(core.api_version), core.driver_version);
    if core.api_version < vk::API_VERSION_1_3 {
        println!("  below Vulkan 1.3: not looked at further");
        return Ok(());
    }
    let extensions = unsafe { instance.enumerate_device_extension_properties(card) }?;
    let has = |name: &CStr| extensions.iter().any(|e| e.extension_name_as_c_str() == Ok(name));

    // Properties.
    let mut p11 = vk::PhysicalDeviceVulkan11Properties::default();
    let mut p12 = vk::PhysicalDeviceVulkan12Properties::default();
    let mut p13 = vk::PhysicalDeviceVulkan13Properties::default();
    let mut descriptor_buffer_p = vk::PhysicalDeviceDescriptorBufferPropertiesEXT::default();
    let mut structure_p = vk::PhysicalDeviceAccelerationStructurePropertiesKHR::default();
    let mut mesh_p = vk::PhysicalDeviceMeshShaderPropertiesEXT::default();
    let mut host_memory_p = vk::PhysicalDeviceExternalMemoryHostPropertiesEXT::default();
    {
        let mut p = vk::PhysicalDeviceProperties2::default().push_next(&mut p11).push_next(&mut p12).push_next(&mut p13);
        if has(c"VK_EXT_descriptor_buffer") {
            p = p.push_next(&mut descriptor_buffer_p);
        }
        if has(c"VK_KHR_acceleration_structure") {
            p = p.push_next(&mut structure_p);
        }
        if has(c"VK_EXT_mesh_shader") {
            p = p.push_next(&mut mesh_p);
        }
        if has(c"VK_EXT_external_memory_host") {
            p = p.push_next(&mut host_memory_p);
        }
        unsafe { instance.get_physical_device_properties2(card, &mut p) };
    }
    println!(
        "  driver: {:?} \"{}\" \"{}\", conformance {}.{}.{}.{}",
        p12.driver_id,
        text(p12.driver_name_as_c_str()),
        text(p12.driver_info_as_c_str()),
        p12.conformance_version.major,
        p12.conformance_version.minor,
        p12.conformance_version.subminor,
        p12.conformance_version.patch
    );

    println!("  device extensions ({} in all; * = the probe's device is made with it):", extensions.len());
    for Wanted(name, enable, what) in DEVICE_EXTENSIONS {
        let there = has(name);
        println!("    {}{} {} ({what})", name.to_string_lossy(), if *enable && there { "*" } else { "" }, yes(there));
    }

    // Features, and the device made with all of them that are there.
    let mut f11 = vk::PhysicalDeviceVulkan11Features::default();
    let mut f12 = vk::PhysicalDeviceVulkan12Features::default();
    let mut f13 = vk::PhysicalDeviceVulkan13Features::default();
    let mut descriptor_buffer = vk::PhysicalDeviceDescriptorBufferFeaturesEXT::default();
    let mut mutable = vk::PhysicalDeviceMutableDescriptorTypeFeaturesEXT::default();
    let mut robustness = vk::PhysicalDeviceRobustness2FeaturesEXT::default();
    let mut structure = vk::PhysicalDeviceAccelerationStructureFeaturesKHR::default();
    let mut ray_query = vk::PhysicalDeviceRayQueryFeaturesKHR::default();
    let mut mesh = vk::PhysicalDeviceMeshShaderFeaturesEXT::default();
    let mut shading_rate = vk::PhysicalDeviceFragmentShadingRateFeaturesKHR::default();
    let mut depth_clip = vk::PhysicalDeviceDepthClipEnableFeaturesEXT::default();
    let mut border = vk::PhysicalDeviceCustomBorderColorFeaturesEXT::default();
    let mut library = vk::PhysicalDeviceGraphicsPipelineLibraryFeaturesEXT::default();
    let mut maintenance5 = vk::PhysicalDeviceMaintenance5FeaturesKHR::default();
    let families = unsafe { instance.get_physical_device_queue_family_properties(card) };
    let priorities = [1.0f32];
    let queues: Vec<vk::DeviceQueueCreateInfo<'_>> = (0..families.len() as u32)
        .map(|family| vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&priorities))
        .collect();
    let enabled: Vec<*const c_char> =
        DEVICE_EXTENSIONS.iter().filter(|w| w.1 && has(w.0)).map(|w| w.0.as_ptr()).collect();
    let (features, device) = {
        let mut f = vk::PhysicalDeviceFeatures2::default().push_next(&mut f11).push_next(&mut f12).push_next(&mut f13);
        if has(c"VK_EXT_descriptor_buffer") {
            f = f.push_next(&mut descriptor_buffer);
        }
        if has(c"VK_EXT_mutable_descriptor_type") {
            f = f.push_next(&mut mutable);
        }
        if has(c"VK_EXT_robustness2") {
            f = f.push_next(&mut robustness);
        }
        if has(c"VK_KHR_acceleration_structure") {
            f = f.push_next(&mut structure);
        }
        if has(c"VK_KHR_ray_query") {
            f = f.push_next(&mut ray_query);
        }
        if has(c"VK_EXT_mesh_shader") {
            f = f.push_next(&mut mesh);
        }
        if has(c"VK_KHR_fragment_shading_rate") {
            f = f.push_next(&mut shading_rate);
        }
        if has(c"VK_EXT_depth_clip_enable") {
            f = f.push_next(&mut depth_clip);
        }
        if has(c"VK_EXT_custom_border_color") {
            f = f.push_next(&mut border);
        }
        if has(c"VK_EXT_graphics_pipeline_library") {
            f = f.push_next(&mut library);
        }
        if has(c"VK_KHR_maintenance5") {
            f = f.push_next(&mut maintenance5);
        }
        unsafe { instance.get_physical_device_features2(card, &mut f) };
        // The device is asked for every feature the card said, in the
        // same chain: the features of the extensions it is made with.
        let info = vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&enabled).push_next(&mut f);
        let device = unsafe { instance.create_device(card, &info, None) };
        (f.features, device)
    };

    features!("features, Vulkan 1.0", features, [
        robust_buffer_access, full_draw_index_uint32, image_cube_array, independent_blend, geometry_shader,
        tessellation_shader, sample_rate_shading, dual_src_blend, logic_op, multi_draw_indirect,
        draw_indirect_first_instance, depth_clamp, depth_bias_clamp, fill_mode_non_solid, depth_bounds, wide_lines,
        multi_viewport, sampler_anisotropy, texture_compression_bc, occlusion_query_precise,
        pipeline_statistics_query, vertex_pipeline_stores_and_atomics, fragment_stores_and_atomics,
        shader_image_gather_extended, shader_storage_image_extended_formats, shader_storage_image_multisample,
        shader_storage_image_read_without_format, shader_storage_image_write_without_format,
        shader_uniform_buffer_array_dynamic_indexing, shader_sampled_image_array_dynamic_indexing,
        shader_storage_buffer_array_dynamic_indexing, shader_storage_image_array_dynamic_indexing,
        shader_clip_distance, shader_cull_distance, shader_float64, shader_int64, shader_int16,
        shader_resource_min_lod, sparse_binding, sparse_residency_buffer, sparse_residency_image2_d,
        sparse_residency_image3_d, sparse_residency_aliased, variable_multisample_rate,
    ]);
    features!("features, Vulkan 1.1", f11, [
        storage_buffer16_bit_access, multiview, variable_pointers, shader_draw_parameters,
    ]);
    features!("features, Vulkan 1.2", f12, [
        sampler_mirror_clamp_to_edge, draw_indirect_count, storage_buffer8_bit_access, shader_float16, shader_int8,
        descriptor_indexing, shader_sampled_image_array_non_uniform_indexing,
        shader_storage_buffer_array_non_uniform_indexing, shader_storage_image_array_non_uniform_indexing,
        shader_uniform_texel_buffer_array_non_uniform_indexing, shader_storage_texel_buffer_array_non_uniform_indexing,
        descriptor_binding_sampled_image_update_after_bind, descriptor_binding_storage_image_update_after_bind,
        descriptor_binding_storage_buffer_update_after_bind, descriptor_binding_uniform_buffer_update_after_bind,
        descriptor_binding_uniform_texel_buffer_update_after_bind,
        descriptor_binding_storage_texel_buffer_update_after_bind, descriptor_binding_update_unused_while_pending,
        descriptor_binding_partially_bound, descriptor_binding_variable_descriptor_count, runtime_descriptor_array,
        sampler_filter_minmax, scalar_block_layout, imageless_framebuffer, separate_depth_stencil_layouts,
        host_query_reset, timeline_semaphore, buffer_device_address, vulkan_memory_model,
        shader_output_viewport_index, shader_output_layer, subgroup_broadcast_dynamic_id,
    ]);
    features!("features, Vulkan 1.3", f13, [
        robust_image_access, inline_uniform_block, pipeline_creation_cache_control, private_data,
        shader_demote_to_helper_invocation, shader_terminate_invocation, subgroup_size_control,
        compute_full_subgroups, synchronization2, texture_compression_astc_hdr,
        shader_zero_initialize_workgroup_memory, dynamic_rendering, shader_integer_dot_product, maintenance4,
    ]);
    features!("features, VK_EXT_descriptor_buffer", descriptor_buffer, [
        descriptor_buffer, descriptor_buffer_capture_replay, descriptor_buffer_image_layout_ignored,
        descriptor_buffer_push_descriptors,
    ]);
    features!("features, VK_EXT_mutable_descriptor_type", mutable, [mutable_descriptor_type]);
    features!("features, VK_EXT_robustness2", robustness, [robust_buffer_access2, robust_image_access2, null_descriptor]);
    features!("features, VK_KHR_acceleration_structure", structure, [
        acceleration_structure, acceleration_structure_capture_replay, acceleration_structure_indirect_build,
        acceleration_structure_host_commands, descriptor_binding_acceleration_structure_update_after_bind,
    ]);
    features!("features, VK_KHR_ray_query", ray_query, [ray_query]);
    features!("features, VK_EXT_mesh_shader", mesh, [
        task_shader, mesh_shader, multiview_mesh_shader, primitive_fragment_shading_rate_mesh_shader,
        mesh_shader_queries,
    ]);
    features!("features, VK_KHR_fragment_shading_rate", shading_rate, [
        pipeline_fragment_shading_rate, primitive_fragment_shading_rate, attachment_fragment_shading_rate,
    ]);
    features!("features, VK_EXT_depth_clip_enable", depth_clip, [depth_clip_enable]);
    features!("features, VK_EXT_custom_border_color", border, [custom_border_colors, custom_border_color_without_format]);
    features!("features, VK_EXT_graphics_pipeline_library", library, [graphics_pipeline_library]);
    features!("features, VK_KHR_maintenance5", maintenance5, [maintenance5]);

    let limits = &core.limits;
    values!("limits", limits, [
        max_image_dimension2_d, max_image_dimension3_d, max_image_array_layers, max_texel_buffer_elements,
        max_uniform_buffer_range, max_storage_buffer_range, max_push_constants_size, max_memory_allocation_count,
        max_sampler_allocation_count, buffer_image_granularity, sparse_address_space_size, max_bound_descriptor_sets,
        max_per_stage_descriptor_samplers, max_per_stage_descriptor_sampled_images,
        max_per_stage_descriptor_storage_images, max_per_stage_descriptor_storage_buffers,
        max_per_stage_resources, max_descriptor_set_samplers, max_descriptor_set_sampled_images,
        max_descriptor_set_storage_images, max_descriptor_set_storage_buffers, max_vertex_input_attributes,
        max_vertex_input_bindings, max_fragment_output_attachments, max_compute_work_group_count,
        max_compute_work_group_invocations, max_compute_shared_memory_size, max_draw_indirect_count,
        max_sampler_anisotropy, max_viewports, max_color_attachments, min_memory_map_alignment,
        min_texel_buffer_offset_alignment, min_uniform_buffer_offset_alignment, min_storage_buffer_offset_alignment,
        optimal_buffer_copy_offset_alignment, optimal_buffer_copy_row_pitch_alignment, non_coherent_atom_size,
        timestamp_compute_and_graphics, timestamp_period,
    ]);
    values!("sparse properties", core.sparse_properties, [
        residency_standard2_d_block_shape, residency_standard3_d_block_shape, residency_aligned_mip_size,
        residency_non_resident_strict,
    ]);
    values!("properties, Vulkan 1.1 (waves are subgroups)", p11, [
        subgroup_size, subgroup_supported_stages, subgroup_supported_operations,
        subgroup_quad_operations_in_all_stages, max_memory_allocation_size, max_per_set_descriptors,
    ]);
    values!("properties, Vulkan 1.2", p12, [
        max_update_after_bind_descriptors_in_all_pools, shader_uniform_buffer_array_non_uniform_indexing_native,
        shader_sampled_image_array_non_uniform_indexing_native, robust_buffer_access_update_after_bind,
        max_per_stage_descriptor_update_after_bind_samplers, max_per_stage_descriptor_update_after_bind_sampled_images,
        max_per_stage_descriptor_update_after_bind_storage_images,
        max_per_stage_descriptor_update_after_bind_storage_buffers, max_per_stage_update_after_bind_resources,
        max_descriptor_set_update_after_bind_samplers, max_descriptor_set_update_after_bind_sampled_images,
        max_descriptor_set_update_after_bind_storage_images, max_descriptor_set_update_after_bind_storage_buffers,
        max_descriptor_set_update_after_bind_uniform_buffers, max_timeline_semaphore_value_difference,
        shader_signed_zero_inf_nan_preserve_float32, shader_denorm_preserve_float32,
        shader_rounding_mode_rte_float32,
    ]);
    values!("properties, Vulkan 1.3", p13, [
        min_subgroup_size, max_subgroup_size, max_compute_workgroup_subgroups, required_subgroup_size_stages,
        max_inline_uniform_block_size, max_buffer_size,
    ]);
    if has(c"VK_EXT_descriptor_buffer") {
        values!("properties, VK_EXT_descriptor_buffer", descriptor_buffer_p, [
            combined_image_sampler_descriptor_single_array, bufferless_push_descriptors,
            allow_sampler_image_view_post_submit_creation, descriptor_buffer_offset_alignment,
            max_descriptor_buffer_bindings, max_resource_descriptor_buffer_bindings,
            max_sampler_descriptor_buffer_bindings, sampler_descriptor_size, sampled_image_descriptor_size,
            storage_image_descriptor_size, uniform_texel_buffer_descriptor_size, storage_texel_buffer_descriptor_size,
            uniform_buffer_descriptor_size, storage_buffer_descriptor_size, acceleration_structure_descriptor_size,
            max_sampler_descriptor_buffer_range, max_resource_descriptor_buffer_range,
            sampler_descriptor_buffer_address_space_size, resource_descriptor_buffer_address_space_size,
            descriptor_buffer_address_space_size,
        ]);
    }
    if has(c"VK_KHR_acceleration_structure") {
        values!("properties, VK_KHR_acceleration_structure", structure_p, [
            max_geometry_count, max_instance_count, max_primitive_count,
            max_descriptor_set_update_after_bind_acceleration_structures,
            min_acceleration_structure_scratch_offset_alignment,
        ]);
    }
    if has(c"VK_EXT_mesh_shader") {
        values!("properties, VK_EXT_mesh_shader", mesh_p, [
            max_task_work_group_total_count, max_task_work_group_invocations, max_task_payload_size,
            max_mesh_work_group_total_count, max_mesh_work_group_invocations, max_mesh_output_vertices,
            max_mesh_output_primitives, max_mesh_output_layers, max_preferred_mesh_work_group_invocations,
            prefers_compact_vertex_output, prefers_compact_primitive_output,
        ]);
    }
    if has(c"VK_EXT_external_memory_host") {
        values!("properties, VK_EXT_external_memory_host", host_memory_p, [min_imported_host_pointer_alignment]);
    }

    println!("    depth and packed formats, as an attachment or sampled:");
    for format in [
        vk::Format::D16_UNORM,
        vk::Format::X8_D24_UNORM_PACK32,
        vk::Format::D24_UNORM_S8_UINT,
        vk::Format::D32_SFLOAT,
        vk::Format::D32_SFLOAT_S8_UINT,
        vk::Format::B5G6R5_UNORM_PACK16,
        vk::Format::A1R5G5B5_UNORM_PACK16,
        vk::Format::A4R4G4B4_UNORM_PACK16,
    ] {
        let of = unsafe { instance.get_physical_device_format_properties(card, format) };
        println!("      {format:?} {:?}", of.optimal_tiling_features);
    }

    let mut budget = vk::PhysicalDeviceMemoryBudgetPropertiesEXT::default();
    let memory = {
        let mut m = vk::PhysicalDeviceMemoryProperties2::default();
        if has(c"VK_EXT_memory_budget") {
            m = m.push_next(&mut budget);
        }
        unsafe { instance.get_physical_device_memory_properties2(card, &mut m) };
        m.memory_properties
    };
    println!("    memory heaps:");
    for (i, heap) in memory.memory_heaps_as_slice().iter().enumerate() {
        let types: Vec<String> = memory
            .memory_types_as_slice()
            .iter()
            .filter(|t| t.heap_index as usize == i)
            .map(|t| format!("{:?}", t.property_flags))
            .collect();
        print!("      heap {i}: {} MiB {:?}", mib(heap.size), heap.flags);
        if has(c"VK_EXT_memory_budget") {
            print!(", budget {} MiB, in use {} MiB", mib(budget.heap_budget[i]), mib(budget.heap_usage[i]));
        }
        println!("; types: {}", types.join("; "));
    }
    println!("    queue families:");
    for (i, family) in families.iter().enumerate() {
        println!(
            "      family {i}: {} queue(s), {:?}, timestamps of {} bits",
            family.queue_count, family.queue_flags, family.timestamp_valid_bits
        );
    }

    let device = Device(device.context("vkCreateDevice with the starred extensions and every feature above that is there")?);
    println!(
        "    device: made with {} of the extensions above and every feature the card said, a queue of each family",
        enabled.len()
    );
    made(&device.0, families.len() as u32, has(c"VK_KHR_acceleration_structure"))
}

/// What is asked of the device once made.
fn made(device: &ash::Device, families: u32, structures: bool) -> Result<()> {
    // SAFETY (the whole function): a live device; each structure given to
    // a call lives through it.
    for family in 0..families {
        let queue = unsafe { device.get_device_queue(family, 0) };
        unsafe { device.queue_wait_idle(queue) }.with_context(|| format!("vkQueueWaitIdle, family {family}"))?;
    }
    // One binding of each descriptor type, as large as the layer's host
    // heaps are (`crates/larp-gpu/src/descriptor/host.rs`: 2^21 views, 2048
    // samplers), written while bound and not all of it valid.
    println!("    binding arrays written while bound (update after bind, partially bound), by type:");
    let mut types = vec![
        (vk::DescriptorType::SAMPLED_IMAGE, 1u32 << 21),
        (vk::DescriptorType::STORAGE_IMAGE, 1 << 21),
        (vk::DescriptorType::UNIFORM_TEXEL_BUFFER, 1 << 21),
        (vk::DescriptorType::STORAGE_TEXEL_BUFFER, 1 << 21),
        (vk::DescriptorType::UNIFORM_BUFFER, 1 << 21),
        (vk::DescriptorType::STORAGE_BUFFER, 1 << 21),
        (vk::DescriptorType::SAMPLER, 2048),
    ];
    if structures {
        types.push((vk::DescriptorType::ACCELERATION_STRUCTURE_KHR, 1 << 21));
    }
    for (kind, count) in types {
        let bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(kind)
            .descriptor_count(count)
            .stage_flags(vk::ShaderStageFlags::ALL)];
        let flags = [vk::DescriptorBindingFlags::UPDATE_AFTER_BIND
            | vk::DescriptorBindingFlags::PARTIALLY_BOUND
            | vk::DescriptorBindingFlags::UPDATE_UNUSED_WHILE_PENDING
            | vk::DescriptorBindingFlags::VARIABLE_DESCRIPTOR_COUNT];
        let mut binding_flags = vk::DescriptorSetLayoutBindingFlagsCreateInfo::default().binding_flags(&flags);
        let info = vk::DescriptorSetLayoutCreateInfo::default()
            .flags(vk::DescriptorSetLayoutCreateFlags::UPDATE_AFTER_BIND_POOL)
            .bindings(&bindings)
            .push_next(&mut binding_flags);
        let mut variable = vk::DescriptorSetVariableDescriptorCountLayoutSupport::default();
        let supported = {
            let mut support = vk::DescriptorSetLayoutSupport::default().push_next(&mut variable);
            unsafe { device.get_descriptor_set_layout_support(&info, &mut support) };
            support.supported != 0
        };
        println!(
            "      {kind:?} x {count}: {} (the most in such a binding: {})",
            yes(supported),
            variable.max_variable_descriptor_count
        );
    }
    // A fence: a timeline semaphore signalled from the processor and waited for.
    let mut timeline = vk::SemaphoreTypeCreateInfo::default().semaphore_type(vk::SemaphoreType::TIMELINE).initial_value(0);
    let info = vk::SemaphoreCreateInfo::default().push_next(&mut timeline);
    let semaphore = unsafe { device.create_semaphore(&info, None) }.context("a timeline semaphore")?;
    let reached = (|| -> Result<u64> {
        unsafe {
            device.signal_semaphore(&vk::SemaphoreSignalInfo::default().semaphore(semaphore).value(1))?;
            let semaphores = [semaphore];
            let values = [1u64];
            device.wait_semaphores(&vk::SemaphoreWaitInfo::default().semaphores(&semaphores).values(&values), 1_000_000_000)?;
            Ok(device.get_semaphore_counter_value(semaphore)?)
        }
    })();
    unsafe { device.destroy_semaphore(semaphore, None) };
    println!("    timeline semaphore: signalled and waited for, at {}", reached.context("the timeline semaphore")?);
    unsafe { device.device_wait_idle() }.context("vkDeviceWaitIdle")?;
    Ok(())
}
