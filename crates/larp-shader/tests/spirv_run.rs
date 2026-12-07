//! Two settings of the translator, run against each other: the compute
//! programs of `dxil_spirv.rs` translated with one set of clean-up passes
//! (`LARP_SHADER_OPT`) and with another, each translation converted by
//! `dxil-spirv` and run on a Vulkan device, and everything the two runs
//! leave in memory compared byte for byte. A pass of the translator's
//! clean-up is exact (`emit/bitcode/opt.rs`): the same values and the same
//! effects for every input. This is where that is run, not read.
//!
//! What a run is given, the same for both translations:
//!
//! - **Root constants**: four dwords. The programs of one opcode take them
//!   as the instruction's operands, so they are numbers that arithmetic
//!   treats apart ([`NUMBERS`]: zeros of both signs, denormals, infinities,
//!   quiet and signalling NaNs, shift counts around the width), in pairs,
//!   and random ones; the opcodes of 16-bit floats also f32 values around
//!   every edge of a half. The written programs take them as indices and
//!   offsets: small ones, and ones no buffer holds.
//! - **The host's side** ([`World`]), by state ([`STATES`]): the lists of
//!   view slots, the table of view shifts, the view heap. The states a
//!   host makes (slots, shifts of 0 to 12 bytes, bytes named by their place
//!   in the heap view) and states no host makes (a slot past the heap, a
//!   place past the heap view, a shift near 2^32): a clamp the clean-up
//!   takes out must have been under its bound for these too.
//! - **The view heap's limits** ([`LIMITS`]): none (a process that is not
//!   `larp-gpu`), and those `larp-gpu` sets for a host heap of 2^21 views
//!   and of 1,000,000 (`descriptor/host.rs`, `probe_view_limit`).
//!
//! The translations are made by this test run again as a child with the
//! setting in its environment (`LARP_SHADER_OPT` is read once a process),
//! which leaves the DXIL in a folder.
//!
//! What this is not: a comparison with the console (the expected bytes
//! of `emit/buffer_tests.rs` are that, on a D3D12 device), nor a run on the
//! user's card: the device is whatever Vulkan gives first, here Mesa's
//! `lavapipe` (CPU). Programs that sample or read images, those that ask
//! their wave about its lanes or are of 64-lane waves where the device's
//! waves are not the host's the translation is for (`lavapipe`'s have 8
//! lanes), and those the converter refuses are not run, and are counted;
//! vertex and pixel programs are not left at all.
//! Bindings are the harness's own: every root view is a root descriptor
//! (an address in the push constants), every heap view a storage buffer.
//!
//! Needs `LARP_DXIL_SPIRV` (else `dxil-spirv` on `PATH`), `llvm-mc` and
//! `llvm-objcopy` (LLVM 18), and a Vulkan 1.3 driver with null
//! descriptors, robust buffer access and buffer device addresses
//! (`mesa-vulkan-drivers`). `LARP_RUN_OLD` and `LARP_RUN_NEW` name the two
//! settings (`LARP_SHADER_OPT` values; `-`: unset): by default every pass
//! but those of [`NEW_PASSES`] against every pass.

#![cfg(target_os = "linux")]

#[path = "dxil_spirv/container.rs"]
#[allow(dead_code)]
mod container;
#[path = "dxil_spirv/fixtures.rs"]
#[allow(dead_code)]
mod fixtures;
#[path = "dxil_spirv/programs.rs"]
mod programs;

use std::ffi::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::process::Command;

use ash::vk;
use container::{Shape, Stage, TABLE, UAV};
use larp_shader::emit::{self, HostShader};
use larp_shader::{HwStage, RootType};

/// The passes this comparison was written for (`opt::BITS`, `opt::SLOT`,
/// `opt::HALF`): the old setting is every pass but these.
const NEW_PASSES: u32 = 128 | 256 | 512;
/// Every pass before them (`opt::ALL` then).
const OLD_PASSES: u32 = 0x7f;

/// The null slot at the end of the view heap and the one at the end of the
/// title's slots, as `larp-gpu` tells the translator (`title_end`: the
/// heap's size less 2 + 2^17 + 2^18).
const LIMITS: [(u32, u32); 3] = [(0, 0), ((1 << 21) - 1, (1 << 21) - 2 - (1 << 17) - (1 << 18)), (999_999, 1_000_000 - 2 - (1 << 17) - (1 << 18))];

/// Operands that arithmetic treats apart.
const NUMBERS: [u32; 26] = [
    0, 0x8000_0000, 1, 0x007f_ffff, 0x0080_0000, 0x8000_0001, 0x3f80_0000, 0xbf80_0000, 0x3f00_0000, 0x4000_0000, 0x7f7f_ffff, 0x7f80_0000, 0xff80_0000,
    0x7fc0_0000, 0x7fa0_0000, 0xffc0_0001, 0xffff_ffff, 31, 32, 33, 0x7fff_ffff, 0x100, 0x41c8_0000, 0x3eaa_aaab, 0x0000_3c00, 0xc2f6_e979,
];

/// The runs of a 16-bit float opcode's program over the edges of a half
/// ([`constants`]).
const HALF_EDGES: usize = 2 * 60 * 16;

/// What a host has set up when a program runs, by number.
const STATES: [&str; 7] = [
    "slots, no shift",
    "slots, shifts of 0 to 12 bytes",
    "bytes in the heap view",
    "slots and bytes in the heap view, shifts",
    "slots past the heap",
    "bytes past the heap view",
    "shifts near 2^32",
];
/// The states of [`STATES`] a host can be in.
const HOST_STATES: usize = 4;

/// The views a list names: 48 of 256 bytes from this slot on.
const FIRST_VIEW: u32 = 8;
const VIEWS: u32 = 48;
const VIEW_BYTES: u64 = 256;
/// The bytes of the heap view.
const HEAP_VIEW_BYTES: u64 = 4096;
/// The bytes of the lists, and of a title's root view.
const ROOT_BYTES: u64 = 1 << 16;
/// The slots of the device's view heap: those of the largest host heap.
const HEAP_SLOTS: u32 = 1 << 21;

unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// A translation as the child leaves it: the DXIL in `<n>.dxil`, this in
/// `<n>.txt`.
struct Left {
    name: String,
    /// Root views: (kind, slot), in the order of the push constants.
    roots: Vec<(String, u8)>,
    /// User data: (dword, root type, slot, dword of the parameter).
    user: Vec<(u32, String, u8, u32)>,
    dwords: u32,
    wave: u32,
    /// One of the programs of one opcode.
    one_opcode: bool,
    /// A program of 64-lane console waves.
    wave64: bool,
}

fn root_name(root: RootType) -> String {
    match root {
        RootType::Constants => "constants".to_owned(),
        RootType::Table => "table".to_owned(),
        RootType::Other(kind) => format!("other{kind}"),
        other => format!("{other:?}").to_lowercase(),
    }
}

fn leave(folder: &Path, n: usize, name: &str, shader: &HostShader, wave: u32, one_opcode: bool, wave64: bool) {
    let mut text = format!("{name}\n{wave} {} {} {}\n", shader.user_data_dwords(), u8::from(one_opcode), u8::from(wave64));
    let roots = [("cbv", &shader.root_cbvs), ("srv", &shader.root_srvs), ("uav", &shader.root_uavs)];
    let roots: Vec<String> = roots.iter().flat_map(|(kind, slots)| slots.iter().map(move |s| format!("{kind}:{s}"))).collect();
    text.push_str(&roots.join(" "));
    text.push('\n');
    let user: Vec<String> = shader.user_data.iter().map(|u| format!("{}:{}:{}:{}", u.index, root_name(u.root), u.slot, u.dword)).collect();
    text.push_str(&user.join(" "));
    text.push('\n');
    std::fs::write(folder.join(format!("{n}.txt")), text).expect("the translation's bindings are written");
    std::fs::write(folder.join(format!("{n}.dxil")), &shader.dxil).expect("the DXIL is written");
}

fn left(folder: &Path, n: usize) -> Option<Left> {
    let text = std::fs::read_to_string(folder.join(format!("{n}.txt"))).ok()?;
    let mut lines = text.lines();
    let name = lines.next()?.to_owned();
    let mut numbers = lines.next()?.split(' ').map(|x| x.parse::<u32>().expect("a number"));
    let (wave, dwords, one_opcode, wave64) = (numbers.next()?, numbers.next()?, numbers.next()? != 0, numbers.next()? != 0);
    let roots = lines.next()?.split(' ').filter(|r| !r.is_empty()).map(|r| {
        let (kind, slot) = r.split_once(':').expect("a root view");
        (kind.to_owned(), slot.parse().expect("a slot"))
    });
    let user = lines.next()?.split(' ').filter(|u| !u.is_empty()).map(|u| {
        let f: Vec<&str> = u.split(':').collect();
        (f[0].parse().expect("a dword"), f[1].to_owned(), f[2].parse().expect("a slot"), f[3].parse().expect("a dword"))
    });
    Some(Left { name, roots: roots.collect(), user: user.collect(), dwords, wave, one_opcode, wave64 })
}

/// The child: the compute programs translated under this process's
/// settings, left in the folder `LARP_RUN_LEAVE` names. Nothing without it.
#[test]
#[ignore = "run by `settings_run_alike`"]
fn leave_translations() {
    let Some(folder) = std::env::var_os("LARP_RUN_LEAVE").map(PathBuf::from) else { return };
    let limits = std::env::var("LARP_RUN_LIMITS").expect("LARP_RUN_LIMITS with LARP_RUN_LEAVE");
    let (heap, title) = limits.split_once(',').expect("two limits");
    emit::set_view_heap_limit(heap.parse().expect("a slot"));
    emit::set_view_title_limit(title.parse().expect("a slot"));
    // (a panic of the translator is a program not left; `dxil_spirv.rs` says it)
    std::panic::set_hook(Box::new(|_| {}));
    let mut n = 0;
    let mut take = |name: &str, container: &[u8], wave: u32, one_opcode: bool, wave64: bool| {
        emit::set_host_max_wave(wave);
        if let Ok(Ok(shader)) = std::panic::catch_unwind(|| emit::translate(container))
            && shader.stage == HwStage::Cs
        {
            leave(&folder, n, name, &shader, wave, one_opcode, wave64);
        }
        n += 1;
    };
    let shape = Shape::compute(8, 5 << 1, [1, 1, 1]).constants(4, 0, 0).param(TABLE, 4, 1).used(UAV, TABLE, 0, 4, 4, 1);
    for (what, code) in fixtures::one_opcode_programs() {
        take(&format!("{what} {}", fixtures::opcode_name(&code)), &shape.container(&code), 32, true, false);
    }
    for (k, p) in programs::all().iter().enumerate() {
        if p.shape.stage != Stage::Compute {
            continue;
        }
        let code = fixtures::assemble(&folder, &format!("written-{k}"), p.shape.wave64, p.source);
        let container = p.shape.container(&code);
        let hosts: &[u32] = if p.shape.wave64 { &[64, 32] } else { &[32] };
        for &wave in hosts {
            take(&format!("{} for waves of {wave}", p.name), &container, wave, false, p.shape.wave64);
        }
    }
}

/// A buffer of the device, mapped.
struct Buffer {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    at: *mut u8,
    bytes: u64,
    address: u64,
}

impl Buffer {
    #[allow(clippy::mut_from_ref)]
    fn bytes(&self) -> &mut [u8] {
        // SAFETY: the buffer's whole mapping, which only the one thread of
        // the test reads and writes, between submissions that have ended.
        unsafe { std::slice::from_raw_parts_mut(self.at, self.bytes as usize) }
    }

    fn put(&self, dword: usize, value: u32) {
        self.bytes()[dword * 4..dword * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
}

/// The device, and what every program is run with.
struct World {
    _loader: *mut c_void,
    instance: ash::Instance,
    device: ash::Device,
    queue: vk::Queue,
    pool: vk::CommandPool,
    commands: vk::CommandBuffer,
    descriptors: vk::DescriptorPool,
    set_layout: vk::DescriptorSetLayout,
    set: vk::DescriptorSet,
    layout: vk::PipelineLayout,
    memory_type: u32,
    name: String,
    /// The lanes of the device's waves.
    lanes: u32,
    /// The views the lists name, one after another, then the heap view.
    views: Buffer,
    lists: Buffer,
    shifts: Buffer,
    strides: Buffer,
    directory: Buffer,
    faults: Buffer,
    /// A title's root views: (kind, slot) and the buffer.
    title: Vec<((String, u8), Buffer)>,
}

impl World {
    fn new() -> Self {
        // SAFETY: plain Vulkan calls on objects this function makes; every
        // structure passed lives until the call returns.
        unsafe {
            let loader = dlopen(c"libvulkan.so.1".as_ptr(), 2);
            assert!(!loader.is_null(), "libvulkan.so.1 does not load: no Vulkan loader is installed");
            let entry = dlsym(loader, c"vkGetInstanceProcAddr".as_ptr());
            assert!(!entry.is_null(), "the Vulkan loader has no vkGetInstanceProcAddr");
            let get_instance_proc_addr: vk::PFN_vkGetInstanceProcAddr = std::mem::transmute(entry);
            let entry = ash::Entry::from_static_fn(ash::StaticFn { get_instance_proc_addr });
            let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_3);
            let instance = entry.create_instance(&vk::InstanceCreateInfo::default().application_info(&app), None).expect("a Vulkan instance");
            let physical = *instance.enumerate_physical_devices().expect("the devices").first().expect("a Vulkan device");
            let properties = instance.get_physical_device_properties(physical);
            let name = properties.device_name_as_c_str().map_or_else(|_| "unnamed".to_owned(), |n| n.to_string_lossy().into_owned());
            let mut waves = vk::PhysicalDeviceSubgroupProperties::default();
            instance.get_physical_device_properties2(physical, &mut vk::PhysicalDeviceProperties2::default().push_next(&mut waves));
            let lanes = waves.subgroup_size;
            // Everything the device has, as vkd3d-proton asks for what it
            // uses: the converter's output needs descriptor indexing,
            // buffer addresses and the Vulkan memory model, and the runs
            // null descriptors and bounded buffers.
            let mut robust = vk::PhysicalDeviceRobustness2FeaturesEXT::default();
            let mut v11 = vk::PhysicalDeviceVulkan11Features::default();
            let mut v12 = vk::PhysicalDeviceVulkan12Features::default();
            let mut v13 = vk::PhysicalDeviceVulkan13Features::default();
            let mut features = vk::PhysicalDeviceFeatures2::default().push_next(&mut robust).push_next(&mut v11).push_next(&mut v12).push_next(&mut v13);
            instance.get_physical_device_features2(physical, &mut features);
            let family = instance
                .get_physical_device_queue_family_properties(physical)
                .iter()
                .position(|q| q.queue_flags.contains(vk::QueueFlags::COMPUTE))
                .expect("a compute queue") as u32;
            let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&[1.0])];
            let extensions = [ash::ext::robustness2::NAME.as_ptr()];
            let made = vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&extensions).push_next(&mut features);
            let device = instance.create_device(physical, &made, None).expect("a device with VK_EXT_robustness2");
            let have = (robust.null_descriptor, robust.robust_buffer_access2, v12.buffer_device_address, v12.runtime_descriptor_array, v12.vulkan_memory_model);
            assert!(have == (1, 1, 1, 1, 1), "{name}: null descriptors, robust buffer access, buffer addresses, descriptor arrays, the Vulkan memory model: {have:?}");
            let queue = device.get_device_queue(family, 0);
            let pool = device
                .create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(family).flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER), None)
                .expect("a command pool");
            let commands = device.allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).command_buffer_count(1)).expect("a command buffer")[0];
            // The view heap: storage buffers by slot, as vkd3d-proton's
            // heap of raw and structured buffer views.
            let bindings = [vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(HEAP_SLOTS)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)];
            let flags = [vk::DescriptorBindingFlags::PARTIALLY_BOUND | vk::DescriptorBindingFlags::UPDATE_AFTER_BIND];
            let mut binding_flags = vk::DescriptorSetLayoutBindingFlagsCreateInfo::default().binding_flags(&flags);
            let set_layout = device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default()
                        .bindings(&bindings)
                        .flags(vk::DescriptorSetLayoutCreateFlags::UPDATE_AFTER_BIND_POOL)
                        .push_next(&mut binding_flags),
                    None,
                )
                .expect("the heap's layout");
            let sizes = [vk::DescriptorPoolSize::default().ty(vk::DescriptorType::STORAGE_BUFFER).descriptor_count(HEAP_SLOTS)];
            let descriptors = device
                .create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(1).pool_sizes(&sizes).flags(vk::DescriptorPoolCreateFlags::UPDATE_AFTER_BIND), None)
                .expect("a descriptor pool");
            let layouts = [set_layout];
            let set = device.allocate_descriptor_sets(&vk::DescriptorSetAllocateInfo::default().descriptor_pool(descriptors).set_layouts(&layouts)).expect("the heap")[0];
            let ranges = [vk::PushConstantRange::default().stage_flags(vk::ShaderStageFlags::COMPUTE).size(properties.limits.max_push_constants_size)];
            let layout = device.create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts).push_constant_ranges(&ranges), None).expect("a pipeline layout");
            let memory = instance.get_physical_device_memory_properties(physical);
            let wanted = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let memory_type = (0..memory.memory_type_count).find(|&i| memory.memory_types[i as usize].property_flags.contains(wanted)).expect("mapped memory");
            let mut world = World {
                _loader: loader,
                instance,
                device,
                queue,
                pool,
                commands,
                descriptors,
                set_layout,
                set,
                layout,
                memory_type,
                name,
                lanes,
                views: Buffer { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), at: std::ptr::null_mut(), bytes: 0, address: 0 },
                lists: Buffer { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), at: std::ptr::null_mut(), bytes: 0, address: 0 },
                shifts: Buffer { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), at: std::ptr::null_mut(), bytes: 0, address: 0 },
                strides: Buffer { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), at: std::ptr::null_mut(), bytes: 0, address: 0 },
                directory: Buffer { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), at: std::ptr::null_mut(), bytes: 0, address: 0 },
                faults: Buffer { buffer: vk::Buffer::null(), memory: vk::DeviceMemory::null(), at: std::ptr::null_mut(), bytes: 0, address: 0 },
                title: Vec::new(),
            };
            world.views = world.buffer(u64::from(VIEWS) * VIEW_BYTES + HEAP_VIEW_BYTES);
            world.lists = world.buffer(ROOT_BYTES);
            // The host's tables, whole: a root view has no bounds.
            world.shifts = world.buffer(u64::from(emit::SLOT_STRIDES_COUNT) * 4);
            world.strides = world.buffer(u64::from(emit::SLOT_STRIDES_COUNT) * 4);
            world.directory = world.buffer(u64::from(emit::MEMORY_PAGES) * 8);
            world.faults = world.buffer(u64::from(emit::MEMORY_FAULTS) * 4);
            world.fixed();
            world
        }
    }

    fn buffer(&self, bytes: u64) -> Buffer {
        // SAFETY: plain Vulkan calls on the live device.
        unsafe {
            let usage = vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::SHADER_DEVICE_ADDRESS;
            let buffer = self.device.create_buffer(&vk::BufferCreateInfo::default().size(bytes).usage(usage), None).expect("a buffer");
            let needs = self.device.get_buffer_memory_requirements(buffer);
            let mut addressed = vk::MemoryAllocateFlagsInfo::default().flags(vk::MemoryAllocateFlags::DEVICE_ADDRESS);
            let memory = self
                .device
                .allocate_memory(&vk::MemoryAllocateInfo::default().allocation_size(needs.size).memory_type_index(self.memory_type).push_next(&mut addressed), None)
                .expect("memory");
            self.device.bind_buffer_memory(buffer, memory, 0).expect("the buffer's memory");
            let at = self.device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).expect("the mapping").cast();
            let address = self.device.get_buffer_device_address(&vk::BufferDeviceAddressInfo::default().buffer(buffer));
            Buffer { buffer, memory, at, bytes, address }
        }
    }

    /// The view heap for a translator told `limits`: null everywhere but
    /// the views the lists name and the heap view.
    fn heap(&self, limits: (u32, u32)) {
        let null = vk::DescriptorBufferInfo::default().buffer(vk::Buffer::null()).range(vk::WHOLE_SIZE);
        let mut slots = vec![null; HEAP_SLOTS as usize];
        for k in 0..VIEWS {
            slots[(FIRST_VIEW + k) as usize] = vk::DescriptorBufferInfo::default().buffer(self.views.buffer).offset(u64::from(k) * VIEW_BYTES).range(VIEW_BYTES);
        }
        slots[heap_view_slot(limits) as usize] =
            vk::DescriptorBufferInfo::default().buffer(self.views.buffer).offset(u64::from(VIEWS) * VIEW_BYTES).range(HEAP_VIEW_BYTES);
        let write = vk::WriteDescriptorSet::default().dst_set(self.set).dst_binding(0).descriptor_type(vk::DescriptorType::STORAGE_BUFFER).buffer_info(&slots);
        // SAFETY: the live set; `slots` lives until the call returns.
        unsafe { self.device.update_descriptor_sets(&[write], &[]) };
    }

    /// What no state changes and no program writes: the views' strides and
    /// the directory of title memory.
    fn fixed(&self) {
        for k in 0..VIEWS {
            // A view's stride, with the bits of a typed integer view on
            // some: what a program that picks views from the heap reads.
            self.strides.put((FIRST_VIEW + k) as usize, [4, 16, 0, 8 | emit::VIEW_INTEGER, 1, 4 | emit::VIEW_INTEGER | emit::VIEW_SIGNED][k as usize % 6]);
        }
        // Title memory by address: a page's copy (0: none) and its start.
        for page in 0..emit::MEMORY_PAGES as usize {
            self.directory.put(page * 2, page as u32 % 5);
            self.directory.put(page * 2 + 1, (page as u32 % 3) * 64);
        }
    }

    /// The host's side in state `state` ([`STATES`]): the lists and the
    /// views' shifts.
    fn state(&self, state: usize, limits: (u32, u32)) {
        let past = if limits.0 == 0 { HEAP_SLOTS } else { limits.0 + 1 };
        for i in 0..(ROOT_BYTES / 4) as u32 {
            let slot = FIRST_VIEW + i % VIEWS;
            // 16 bytes a unit, inside the heap view.
            let place = emit::BYTES_IN_HEAP | (i % 61);
            let word = match state {
                0 | 1 | 6 => slot,
                2 => place,
                3 if i % 3 == 1 => place,
                3 => slot,
                4 => [past + i, 0x7fff_ffff, past, 0x00ff_ff80][i as usize % 4],
                _ => [0xffff_fff0 | i, emit::BYTES_IN_HEAP | 0x0fff_ff00 | i, 0xf000_0000 | ((HEAP_VIEW_BYTES as u32 / 16) + i)][i as usize % 3],
            };
            self.lists.put(i as usize, word);
        }
        for k in 0..VIEWS {
            let shift = match state {
                1 | 3 => 4 * (k % 4),
                6 => [0xffff_fffc, 0xffff_ff00, 0x8000_0000, 12][k as usize % 4],
                _ => 0,
            };
            self.shifts.put((FIRST_VIEW + k) as usize, shift);
        }
    }

    /// The bytes a program can write, as before any run.
    fn fresh(&self) {
        // Small numbers on 4: a program that takes one as an offset or an
        // index stays inside a title's root view, which has no bounds.
        for (i, dword) in self.views.bytes().as_chunks_mut::<4>().0.iter_mut().enumerate() {
            *dword = ((i as u32 * 44 + 8) & 0xfc).to_le_bytes();
        }
        for (_, buffer) in &self.title {
            for (i, dword) in buffer.bytes().as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *dword = ((i as u32 * 20 + 4) & 0x7c).to_le_bytes();
            }
        }
        self.faults.bytes().fill(0);
    }

    /// Everything a program can have written.
    fn written(&self) -> Vec<u8> {
        let mut all = self.views.bytes().to_vec();
        all.extend_from_slice(self.faults.bytes());
        for (_, buffer) in &self.title {
            all.extend_from_slice(buffer.bytes());
        }
        all
    }

    fn pipeline(&self, spirv: &[u8]) -> Result<(vk::ShaderModule, vk::Pipeline), String> {
        let words: Vec<u32> = spirv.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
        // SAFETY: plain Vulkan calls on the live device.
        unsafe {
            let module = self.device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None).map_err(|e| format!("no shader module: {e}"))?;
            let stage = vk::PipelineShaderStageCreateInfo::default().stage(vk::ShaderStageFlags::COMPUTE).module(module).name(c"main");
            let made = [vk::ComputePipelineCreateInfo::default().stage(stage).layout(self.layout)];
            match self.device.create_compute_pipelines(vk::PipelineCache::null(), &made, None) {
                Ok(pipelines) => Ok((module, pipelines[0])),
                Err((_, e)) => {
                    self.device.destroy_shader_module(module, None);
                    Err(format!("no pipeline: {e}"))
                }
            }
        }
    }

    fn run(&self, pipeline: vk::Pipeline, push: &[u8]) {
        // SAFETY: plain Vulkan calls on the live device; the one command
        // buffer is recorded again only after its submission has ended.
        unsafe {
            let d = &self.device;
            d.begin_command_buffer(self.commands, &vk::CommandBufferBeginInfo::default()).expect("recording");
            d.cmd_bind_pipeline(self.commands, vk::PipelineBindPoint::COMPUTE, pipeline);
            d.cmd_bind_descriptor_sets(self.commands, vk::PipelineBindPoint::COMPUTE, self.layout, 0, &[self.set], &[]);
            d.cmd_push_constants(self.commands, self.layout, vk::ShaderStageFlags::COMPUTE, 0, push);
            d.cmd_dispatch(self.commands, 1, 1, 1);
            d.end_command_buffer(self.commands).expect("recorded");
            let commands = [self.commands];
            d.queue_submit(self.queue, &[vk::SubmitInfo::default().command_buffers(&commands)], vk::Fence::null()).expect("submitted");
            d.queue_wait_idle(self.queue).expect("run");
        }
    }

    fn release(&self, buffer: &Buffer) {
        // SAFETY: the buffer and its memory, which nothing uses any more.
        unsafe {
            self.device.destroy_buffer(buffer.buffer, None);
            self.device.free_memory(buffer.memory, None);
        }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        for buffer in [&self.views, &self.lists, &self.shifts, &self.strides, &self.directory, &self.faults] {
            self.release(buffer);
        }
        for (_, buffer) in &self.title {
            self.release(buffer);
        }
        // SAFETY: every submission has ended (`run` waits), and nothing
        // made from these is left.
        unsafe {
            self.device.destroy_pipeline_layout(self.layout, None);
            self.device.destroy_descriptor_pool(self.descriptors, None);
            self.device.destroy_descriptor_set_layout(self.set_layout, None);
            self.device.destroy_command_pool(self.pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

/// `emit::heap_view_slot` of a translator told `limits`.
fn heap_view_slot(limits: (u32, u32)) -> u32 {
    limits.1 + 1
}

/// The root constants of run `run` of a program: operands for one of one
/// opcode, indices and offsets for a written one (`wild`: also ones no
/// buffer holds).
fn constants(one_opcode: bool, wild: bool, run: usize) -> [u32; 4] {
    // (xorshift: the same numbers every run of the test)
    let random = |seed: usize| {
        let mut x = (seed as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        std::array::from_fn(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 16) as u32
        })
    };
    let n = NUMBERS.len();
    if one_opcode {
        // Each number with itself, the next and one further on; then
        // random bits.
        return match run {
            r if r < 3 * n => {
                let (i, step) = (r / 3, [0, 1, 7][r % 3]);
                [NUMBERS[i], NUMBERS[(i + step) % n], NUMBERS[(i + 2 * step + 3) % n], NUMBERS[(i + 11) % n]]
            }
            r if r < 3 * n + 22 => random(r),
            // Around the edges of a half: every exponent from below the
            // least denormal half to above the largest, with mantissas on
            // and beside a tie.
            r => {
                const MANTISSAS: [u32; 16] =
                    [0, 1, 0xfff, 0x1000, 0x1001, 0x1fff, 0x2000, 0x3000, 0x3001, 0x7f_e000, 0x7f_efff, 0x7f_f000, 0x7f_ffff, 0x40_0000, 0x20_0001, 0x55_5555];
                let r = r - (3 * n + 22);
                let edge = (r as u32 & 1) << 31 | (88 + r as u32 / 2 % 60) << 23 | MANTISSAS[r / 120 % 16];
                let [a, b, c, _] = random(r);
                [edge, a, b, c]
            }
        };
    }
    const SMALL: [[u32; 4]; 8] = [[0, 1, 2, 3], [4, 0, 1, 7], [16, 32, 5, 1], [3, 3, 3, 3], [0x40, 0x80, 8, 12], [1, 0, 0, 0], [255, 254, 1, 0], [0, 0, 0, 0]];
    const WILD: [[u32; 4]; 4] = [[0xffff_ffff, 0x8000_0000, 0x7fff_ffff, 0xffff_fff0], [0x00ff_ff80, 5, 0x10_0000, 0xffff_fffc], [7, 0xffff_fff8, 3, 0x2000_0000], [0x1f_ffff, 0x20_0000, 0xf_4240, 0x1a_0000]];
    match run {
        r if r < SMALL.len() => SMALL[r],
        r if wild && r < SMALL.len() + WILD.len() => WILD[r - SMALL.len()],
        r if wild => random(r),
        r => random(r).map(|x| x & 0x7c),
    }
}

/// The settings to compare: `LARP_SHADER_OPT`'s value, none for unset.
fn setting(variable: &str, default: Option<u32>) -> Option<String> {
    match std::env::var(variable) {
        Ok(v) if v == "-" => None,
        Ok(v) => Some(v),
        Err(_) => default.map(|passes| passes.to_string()),
    }
}

#[test]
#[ignore = "needs dxil-spirv (LARP_DXIL_SPIRV or PATH), llvm-mc and llvm-objcopy (LLVM 18), and a Vulkan driver (mesa-vulkan-drivers)"]
fn settings_run_alike() {
    let converter = std::env::var_os("LARP_DXIL_SPIRV").map_or_else(|| PathBuf::from("dxil-spirv"), PathBuf::from);
    if let Err(e) = Command::new(&converter).arg("--help").output() {
        panic!("the converter {}: {e}", converter.display());
    }
    let settings = [setting("LARP_RUN_OLD", Some(OLD_PASSES)), setting("LARP_RUN_NEW", Some(OLD_PASSES | NEW_PASSES))];
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("spirv_run");
    let _ = std::fs::remove_dir_all(&root);
    let mut world = World::new();
    let (mut compared, mut same_code, mut runs, mut differences) = (0usize, 0usize, 0usize, Vec::new());
    let mut not_run: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for limits in LIMITS {
        let folders: Vec<PathBuf> = settings
            .iter()
            .enumerate()
            .map(|(k, passes)| {
                let folder = root.join(format!("{}-{}", limits.0, ["old", "new"][k]));
                std::fs::create_dir_all(&folder).expect("a folder for the files");
                let mut child = Command::new(std::env::current_exe().expect("this test"));
                child.args(["--ignored", "--exact", "leave_translations"]).env("LARP_RUN_LEAVE", &folder).env("LARP_RUN_LIMITS", format!("{},{}", limits.0, limits.1));
                match passes {
                    Some(passes) => child.env("LARP_SHADER_OPT", passes),
                    None => child.env_remove("LARP_SHADER_OPT"),
                };
                let out = child.output().expect("the test runs again");
                assert!(out.status.success(), "the translations were not left: {}", String::from_utf8_lossy(&out.stdout));
                folder
            })
            .collect();
        world.heap(limits);
        for n in 0.. {
            let (Some(old), Some(new)) = (left(&folders[0], n), left(&folders[1], n)) else {
                if std::fs::exists(folders[0].join(format!("{n}.txt"))).unwrap_or(false) != std::fs::exists(folders[1].join(format!("{n}.txt"))).unwrap_or(false) {
                    differences.push(format!("program {n}: translates under one setting only"));
                }
                // (the numbers have gaps: programs that do not translate)
                if n > 4096 {
                    break;
                }
                continue;
            };
            let what = format!("{} (heap limits {limits:?})", old.name);
            if (&old.roots, &old.user, old.dwords) != (&new.roots, &new.user, new.dwords) {
                differences.push(format!("{what}: the two translations are bound differently"));
                continue;
            }
            let dxil: Vec<Vec<u8>> = folders.iter().map(|f| std::fs::read(f.join(format!("{n}.dxil"))).expect("the DXIL left")).collect();
            if dxil[0] == dxil[1] {
                same_code += 1;
                continue;
            }
            if old.roots.iter().any(|(kind, slot)| kind == "srv" && emit::sites::is_rtas_slot(*slot)) {
                *not_run.entry("traces a host structure".to_owned()).or_default() += 1;
                continue;
            }
            // Converted: every root view an address in the push constants,
            // then the user data.
            let mut spirv = Vec::new();
            for (folder, _) in folders.iter().zip(&dxil) {
                let (from, to) = (folder.join(format!("{n}.dxil")), folder.join(format!("{n}.spv")));
                let mut bindings = Vec::new();
                for (kind, slot) in &old.roots {
                    bindings.extend(["--root-descriptor".to_owned(), kind.clone(), emit::ROOT_CBV_SPACE.to_string(), slot.to_string()]);
                }
                bindings.extend(["--root-constant".to_owned(), emit::USER_DATA_SPACE.to_string(), "0".to_owned(), "0".to_owned(), old.dwords.to_string()]);
                let out = fixtures::conversion(&converter, &from, &to, HwStage::Cs, old.wave, &bindings, fixtures::BUFFERS[0].1).output().expect("the converter runs");
                spirv.push(out.status.success().then(|| std::fs::read(&to).ok()).flatten());
            }
            let [Some(old_spirv), Some(new_spirv)] = &spirv[..] else {
                if spirv[0].is_some() != spirv[1].is_some() {
                    differences.push(format!("{what}: the converter takes one translation only"));
                } else {
                    *not_run.entry("the converter refuses it".to_owned()).or_default() += 1;
                }
                continue;
            };
            // Images and samplers would share the buffers' binding here.
            let has = |spirv: &[u8], ops: [u32; 2]| {
                let words: Vec<u32> = spirv.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
                let mut at = 5;
                while let Some(&word) = words.get(at) {
                    if ops.contains(&(word & 0xffff)) {
                        return true;
                    }
                    at += (word >> 16).max(1) as usize;
                }
                false
            };
            // A translation is for hosts whose waves are the console's (or
            // half of them, in two host waves): on any other device the
            // lanes it asks its wave about, and the halves of a 64-lane
            // wave that meet in group memory, are not the ones it was
            // written for, and what it leaves differs from run to run.
            // (OpGroupNonUniformElect to OpGroupNonUniformQuadSwap)
            let asks_its_wave = (333..=366).step_by(2).any(|op| has(old_spirv, [op, op + 1]));
            if (old.wave64 || asks_its_wave) && world.lanes != old.wave {
                *not_run.entry(format!("needs waves of {} lanes, the device's have {}", old.wave, world.lanes)).or_default() += 1;
                continue;
            }
            // (OpTypeImage, OpTypeSampler)
            if has(old_spirv, [25, 26]) {
                *not_run.entry("samples or reads images".to_owned()).or_default() += 1;
                continue;
            }
            let pipelines = [world.pipeline(old_spirv), world.pipeline(new_spirv)];
            let [Ok(a), Ok(b)] = pipelines else {
                differences.push(format!("{what}: the device takes no pipeline of it: {:?}", pipelines.iter().filter_map(|p| p.as_ref().err()).collect::<Vec<_>>()));
                continue;
            };
            // A title's own root views: a buffer each.
            let ours = |kind: &str, slot: u8| {
                matches!((kind, slot), ("srv", emit::SLOT_TABLES | emit::SLOT_SHIFTS | emit::SLOT_STRIDES | emit::SLOT_MEMORY) | ("uav", emit::SLOT_FAULTS))
            };
            for (kind, slot) in &old.roots {
                if !ours(kind, *slot) && !world.title.iter().any(|(k, _)| k == &(kind.clone(), *slot)) {
                    let buffer = world.buffer(ROOT_BYTES);
                    world.title.push(((kind.clone(), *slot), buffer));
                }
            }
            let wild = old.roots.iter().all(|(kind, slot)| ours(kind, *slot));
            compared += 1;
            let states = if limits.0 == 0 { HOST_STATES } else { STATES.len() };
            // (an opcode of 16-bit floats, by its name)
            let halves = old.one_opcode && old.name.contains("f16");
            'program: for state in 0..states {
                world.state(state, limits);
                // The operands at length once; a few for every other state.
                let count = match (old.one_opcode, state, limits.0) {
                    (true, 0, 0) if halves => 3 * NUMBERS.len() + 22 + HALF_EDGES,
                    (true, 0, 0) => 3 * NUMBERS.len() + 22,
                    (true, ..) => 4,
                    (false, ..) => 20,
                };
                for run in 0..count {
                    let values = constants(old.one_opcode, wild, run);
                    let mut push = vec![0u8; old.roots.len() * 8 + old.dwords as usize * 4];
                    for (k, (kind, slot)) in old.roots.iter().enumerate() {
                        let buffer = match (kind.as_str(), *slot) {
                            ("srv", emit::SLOT_TABLES) => &world.lists,
                            ("srv", emit::SLOT_SHIFTS) => &world.shifts,
                            ("srv", emit::SLOT_STRIDES) => &world.strides,
                            ("srv", emit::SLOT_MEMORY) => &world.directory,
                            ("uav", emit::SLOT_FAULTS) => &world.faults,
                            _ => &world.title.iter().find(|(key, _)| key == &(kind.clone(), *slot)).expect("made above").1,
                        };
                        push[k * 8..k * 8 + 8].copy_from_slice(&buffer.address.to_le_bytes());
                    }
                    // A table's list is 64 dwords, one list after another.
                    let mut tables: Vec<u8> = old.user.iter().filter(|u| u.1 == "table").map(|u| u.2).collect();
                    tables.dedup();
                    for (index, root, slot, dword) in &old.user {
                        let value = match root.as_str() {
                            "constants" => values[*dword as usize % 4],
                            "table" => tables.iter().position(|t| t == slot).expect("listed") as u32 * 256 * 8,
                            r if r == format!("other{}", emit::USER_VIEW_BIAS) => {
                                if matches!(state, 1 | 3) {
                                    4 * (u32::from(*slot) % 4)
                                } else {
                                    0
                                }
                            }
                            r if r == format!("other{}", emit::USER_MEMORY_BASE) => FIRST_VIEW,
                            r if r == format!("other{}", emit::USER_VIEW_ADDRESS) => 0x1_0040,
                            _ => 0,
                        };
                        let at = old.roots.len() * 8 + *index as usize * 4;
                        push[at..at + 4].copy_from_slice(&value.to_le_bytes());
                    }
                    let mut results = Vec::new();
                    for (_, pipeline) in [&a, &b] {
                        world.fresh();
                        world.run(*pipeline, &push);
                        results.push(world.written());
                    }
                    runs += 1;
                    if results[0] != results[1] {
                        let at = results[0].iter().zip(&results[1]).position(|(x, y)| x != y).expect("a difference");
                        differences.push(format!("{what}: with {} and constants {values:08x?}, byte {at:#x} of what is written is {:#04x} and {:#04x}", STATES[state], results[0][at], results[1][at]));
                        break 'program;
                    }
                }
            }
            // SAFETY: the pipelines' runs have ended (`run` waits).
            unsafe {
                for (module, pipeline) in [a, b] {
                    world.device.destroy_pipeline(pipeline, None);
                    world.device.destroy_shader_module(module, None);
                }
            }
        }
    }
    println!(
        "on {}: {compared} programs whose translations differ between LARP_SHADER_OPT {:?} and {:?} ran alike in {runs} runs each way; {same_code} translations are the same bytes; not run: {not_run:?}",
        world.name, settings[0], settings[1]
    );
    assert!(differences.is_empty(), "{} differences:\n{}", differences.len(), differences.join("\n"));
    assert!(compared > 0, "nothing ran");
    let _ = std::fs::remove_dir_all(&root);
}
