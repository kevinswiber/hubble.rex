//! What does a wgpu device cost in memory before the saver draws anything?
//!
//! Each stage stops a step later than the one before, so the difference
//! between two runs is that step's memory. Run it under `/usr/bin/time -l`
//! and read the peak memory footprint.
//!
//! ```text
//! gpu_device none|adapter|device|frame [usage] [downlevel] [strict] [noflags] [hold]
//! ```
//!
//! The words after the stage change what the device is asked for. `strict`
//! turns off wgpu's test of indirect command buffers. On Metal that test draws
//! once and copies the pixel out when the device opens, and those two passes
//! are most of what a device costs. `hold` keeps the process and its device
//! alive for five seconds after the last step, so a sampler can watch what the
//! memory does next. docs/gpu-pipeline.md has the figures.

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let has = |word: &str| words.iter().any(|w| w == word);
    let stage = words.first().map(String::as_str).unwrap_or("frame");
    if stage == "none" {
        return;
    }
    let hold = || {
        if has("hold") {
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    };

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    if has("noflags") {
        descriptor.flags = wgpu::InstanceFlags::empty();
    }
    if has("strict") {
        descriptor.flags |= wgpu::InstanceFlags::STRICT_WEBGPU_COMPLIANCE;
    }
    let instance = wgpu::Instance::new(descriptor);
    // The same request the saver makes.
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        ..Default::default()
    }))
    .expect("an adapter");
    if stage == "adapter" {
        hold();
        return;
    }

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        memory_hints: if has("usage") {
            wgpu::MemoryHints::MemoryUsage
        } else {
            wgpu::MemoryHints::Performance
        },
        required_limits: if has("downlevel") {
            wgpu::Limits::downlevel_defaults()
        } else {
            wgpu::Limits::default()
        },
        ..Default::default()
    }))
    .expect("a device");
    if stage == "device" {
        hold();
        return;
    }

    // Clear one 64-pixel target and wait for it.
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: 64,
            height: 64,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let view = texture.create_view(&Default::default());
    let mut encoder = device.create_command_encoder(&Default::default());
    drop(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    }));
    queue.submit([encoder.finish()]);
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    hold();
}
