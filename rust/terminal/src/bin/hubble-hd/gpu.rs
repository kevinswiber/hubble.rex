//! A trial, off unless the saver runs with `gpu=1`. The field's traversal
//! records what it would draw, a GPU replays that list and the frame is read
//! back. The CPU painter stays the reference: it paints until the device is
//! ready and again if the device fails. See docs/gpu-trial.md.
use crate::{camera::Size, raster::Raster, trace::GpuStats};
use std::{
    panic,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

/// A texture on the GPU. It is kept in the image it mirrors, so it is
/// released with that image.
#[derive(Clone)]
pub struct Texture {
    id: u64,
    group: wgpu::BindGroup,
}

/// Where an image keeps its texture, empty until one is made.
pub type Slot = OnceLock<Texture>;

#[derive(Clone, Copy)]
pub enum Kind {
    /// The number is a place among the textures of the same tape.
    Light(u32),
    Glow,
    Veil(u32),
    Star,
}

/// One call to the CPU painter. The four vectors are the instance data read
/// by `gpu.wgsl`.
#[derive(Clone, Copy)]
pub struct Prim {
    pub kind: Kind,
    /// The samples the CPU loop visits: left, top, and the exclusive right
    /// and bottom. They can lie outside the frame.
    pub bounds: [f32; 4],
    pub origin: [f32; 4],
    pub texel: [f32; 4],
    pub color: [f32; 4],
    pub extra: [f32; 4],
}

/// One frame's calls and the textures they name.
#[derive(Default)]
pub struct Tape {
    pub prims: Vec<Prim>,
    pub textures: Vec<Texture>,
    /// Textures made during the walk, inside the frame, and the time that
    /// took. Portraits arrive with theirs already made.
    pub loads: u32,
    pub load_time: Duration,
}

pub mod tap {
    use super::{Kind, Loader, Prim, Slot, Tape, Texture};
    use crate::{
        raster::{Mipmaps, Raster},
        scene::Pose,
    };
    use std::{
        cell::{Cell, RefCell},
        time::{Duration, Instant},
    };

    #[derive(Default)]
    struct State {
        loader: Option<Loader>,
        tape: Tape,
        // The texture of the previous call and its place. Neighbors in the
        // list often share one.
        last: Option<(u64, u32)>,
    }

    thread_local! {
        /// While set, record each call and skip the CPU's own drawing.
        static ON: Cell<bool> = const { Cell::new(false) };
        static STATE: RefCell<State> = RefCell::default();
    }

    /// Record on this thread until `finish`. Pass the previous tape back to
    /// reuse its allocations.
    pub fn start(loader: &Loader, mut reuse: Tape) {
        reuse.prims.clear();
        reuse.textures.clear();
        reuse.loads = 0;
        reuse.load_time = Duration::ZERO;
        STATE.with_borrow_mut(|s| {
            s.loader = Some(loader.clone());
            s.tape = reuse;
            s.last = None;
        });
        ON.set(true);
    }

    pub fn finish() -> Tape {
        ON.set(false);
        STATE.with_borrow_mut(|s| {
            s.loader = None;
            std::mem::take(&mut s.tape)
        })
    }

    fn record(prim: impl FnOnce(&mut State) -> Prim) -> bool {
        if !ON.get() {
            return false;
        }
        STATE.with_borrow_mut(|s| {
            let prim = prim(s);
            s.tape.prims.push(prim);
        });
        true
    }

    impl State {
        /// The image's texture and its place in this frame's list. An image
        /// without a texture gets one here, inside the frame.
        fn place(&mut self, slot: &Slot, make: impl FnOnce(&Loader) -> Texture) -> u32 {
            let texture = slot.get_or_init(|| {
                let start = Instant::now();
                let loader = self.loader.as_ref().expect("a loader while recording");
                let texture = make(loader);
                self.tape.loads += 1;
                self.tape.load_time += start.elapsed();
                texture
            });
            if let Some((id, place)) = self.last
                && id == texture.id
            {
                return place;
            }
            let list = &mut self.tape.textures;
            let place = match list.iter().position(|t| t.id == texture.id) {
                Some(place) => place,
                None => {
                    list.push(texture.clone());
                    list.len() - 1
                }
            } as u32;
            self.last = Some((texture.id, place));
            place
        }
    }

    /// The rows and columns visited by `Pose::sample`.
    fn disk(pose: Pose) -> [f32; 4] {
        let [x, y] = pose.center;
        let r = pose.radius;
        [
            (x - r).max(0.).floor(),
            (y - r).max(0.).floor(),
            (x + r).ceil(),
            (y + r).ceil(),
        ]
    }

    /// Texels per sample, the same matrix as `Pose::sample`.
    fn texels(pose: Pose, side: u32) -> [f32; 4] {
        let half = 0.5 * side as f32;
        let (s, c) = pose.angle.sin_cos();
        let (sn, cs) = pose.spin.sin_cos();
        let transform = |x: f32, y: f32| {
            let u = (x * c + y * s) * half / pose.radius;
            let v = (y * c - x * s) * half / (pose.radius * pose.flat);
            (u * cs + v * sn, v * cs - u * sn)
        };
        let (ux, vx) = transform(1., 0.);
        let (uy, vy) = transform(0., 1.);
        [ux, vx, uy, vy]
    }

    pub fn light(pose: Pose, maps: &Mipmaps, rgb: [f32; 3]) -> bool {
        record(|state| {
            let levels = maps.levels();
            let side = levels[0].size[0];
            let place = state.place(maps.texture(), |loader| loader.light(levels));
            let level = (side as f32 / (2. * pose.radius))
                .log2()
                .clamp(0., (levels.len() - 1) as f32);
            Prim {
                kind: Kind::Light(place),
                bounds: disk(pose),
                origin: [pose.center[0], pose.center[1], 0., 0.],
                texel: texels(pose, side),
                color: [rgb[0], rgb[1], rgb[2], 0.],
                extra: [0.5 * side as f32, side as f32, level, 0.],
            }
        })
    }

    pub fn glow([x, y]: [f32; 2], radius: f32, color: [f32; 3], peak: f32) -> bool {
        record(|_| {
            // Follow the bounds in galaxy::glow, including its casts.
            let reach = radius * (peak.ln() + 0.01).sqrt();
            let original = 2.5 * radius;
            let axis = |center: f32| {
                if reach < original {
                    (
                        (center - reach).ceil(),
                        (center + reach).floor().max(0.) + 1.,
                    )
                } else {
                    (
                        (center - original).floor(),
                        (center + original).floor().max(0.) + 1.,
                    )
                }
            };
            let (left, right) = axis(x);
            let (top, bottom) = axis(y);
            Prim {
                kind: Kind::Glow,
                bounds: [left, top, right, bottom],
                origin: [x, y, 0., 0.],
                texel: [0.; 4],
                color: [color[0], color[1], color[2], 0.],
                extra: [1. / (radius * radius), 0., 0., 0.],
            }
        })
    }

    pub fn veil(pose: Pose, sheet: &Raster<4>, slot: &Slot, fade: f32, light: [f32; 3]) -> bool {
        record(|state| {
            let side = sheet.size[0];
            let place = state.place(slot, |loader| loader.veil(sheet));
            Prim {
                kind: Kind::Veil(place),
                bounds: disk(pose),
                origin: [pose.center[0], pose.center[1], 0., 0.],
                texel: texels(pose, side),
                color: [light[0], light[1], light[2], fade],
                extra: [0.5 * side as f32, side as f32, 0., 0.],
            }
        })
    }

    pub fn star([x, y]: [f32; 2], reach: f32, color: [f32; 3], fade: f32) -> bool {
        record(|_| Prim {
            kind: Kind::Star,
            bounds: [
                (x - reach).max(0.).floor(),
                (y - reach).max(0.).floor(),
                (x + reach).ceil(),
                (y + reach).ceil(),
            ],
            origin: [x, y, reach, fade],
            texel: [0.; 4],
            color: [color[0], color[1], color[2], 0.],
            extra: [0.; 4],
        })
    }
}

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const LIGHT: usize = 0;
const GLOW: usize = 1;
const VEIL: usize = 2;
const STAR: usize = 3;
type Instance = [f32; 20];

/// A frame that keeps the painter waiting this long has failed.
const FRAME_LIMIT: Duration = Duration::from_millis(500);

/// The first draw sets the pipelines up in the driver. No frame waits for
/// it, so it may take longer.
const WARM_LIMIT: Duration = Duration::from_secs(5);

/// Why the CPU painter took over, as `GpuStats::failed` reports it.
const NO_DEVICE: u8 = 1;
const LOST: u8 = 2;

fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// What it takes to make a texture. Any thread may hold one, so the portrait
/// worker makes a portrait's texture before a frame needs it.
#[derive(Clone)]
pub struct Loader {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    // The bind group layouts of the light and veil pipelines.
    light: wgpu::BindGroupLayout,
    veil: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl Loader {
    fn create(&self, side: u32, levels: u32) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(side, side),
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    fn write(&self, texture: &wgpu::Texture, level: u32, side: u32, rgba: &[u8]) {
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: level,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * side),
                rows_per_image: Some(side),
            },
            extent(side, side),
        );
    }

    fn bind(&self, layout: &wgpu::BindGroupLayout, texture: &wgpu::Texture) -> Texture {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let view = texture.create_view(&Default::default());
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        Texture {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            group,
        }
    }

    /// An emissive image and its smaller levels, largest first.
    pub fn light(&self, levels: &[Raster<3>]) -> Texture {
        let texture = self.create(levels[0].size[0], levels.len() as u32);
        let mut rgba = Vec::with_capacity(4 * levels[0].pixels.len());
        for (level, image) in levels.iter().enumerate() {
            rgba.clear();
            rgba.extend(image.pixels.iter().flat_map(|&[r, g, b]| [r, g, b, 255]));
            self.write(&texture, level as u32, image.size[0], &rgba);
        }
        self.bind(&self.light, &texture)
    }

    /// A gas sheet. It has light and absorption and a single level.
    pub fn veil(&self, sheet: &Raster<4>) -> Texture {
        let side = sheet.size[0];
        let texture = self.create(side, 1);
        self.write(&texture, 0, side, sheet.pixels.as_flattened());
        self.bind(&self.veil, &texture)
    }

    /// Send what was written to the GPU now, not with the next frame.
    pub fn flush(&self) {
        self.queue.submit(None);
    }
}

struct Draw {
    pipeline: usize,
    texture: Option<u32>,
    start: u32,
    end: u32,
}

struct Target {
    size: Size,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: wgpu::Buffer,
    stride: u32,
}

/// Elapsed time on the calling thread for each part of one frame. The
/// comparison tests read it.
#[derive(Clone, Copy, Default)]
#[cfg_attr(not(test), allow(dead_code))]
pub struct Cost {
    pub draws: usize,
    /// Sort the list into draws and hand the instances to the queue.
    pub build: Duration,
    /// Encode the pass and the copy, then submit.
    pub submit: Duration,
    /// Until the copied frame can be read.
    pub wait: Duration,
    /// Drop the alpha channel and the row padding.
    pub copy: Duration,
}

pub struct Renderer {
    #[cfg_attr(not(test), allow(dead_code))]
    pub adapter: String,
    // The pixel order of whatever the pipelines draw on.
    format: wgpu::TextureFormat,
    loader: Loader,
    pipelines: [wgpu::RenderPipeline; 4],
    // The first error the device reports, including its own loss.
    trouble: Arc<OnceLock<String>>,
    // How long a frame may keep its painter waiting.
    limit: Duration,
    instances: Option<wgpu::Buffer>,
    target: Option<Target>,
    staged: Vec<Instance>,
    glows: Vec<Instance>,
    // Additive light by the place of its texture in the tape.
    lights: Vec<Vec<Instance>>,
    draws: Vec<Draw>,
}

impl Renderer {
    /// Slow: tens of milliseconds, and far longer the first time after a
    /// build. The saver calls this on a thread of its own.
    pub fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        Self::on(&instance, None, FORMAT).map(|(renderer, _)| renderer)
    }

    /// Paint in the given pixel order on an adapter that can show `surface`,
    /// if there is one. The macOS saver draws on its layer this way.
    pub fn on(
        instance: &wgpu::Instance,
        surface: Option<&wgpu::Surface<'_>>,
        format: wgpu::TextureFormat,
    ) -> Result<(Self, wgpu::Adapter), String> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: surface,
            ..Default::default()
        }))
        .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        if info.device_type == wgpu::DeviceType::Cpu {
            // A software renderer would repeat the painter's work, slower.
            return Err(format!("{} renders on the CPU", info.name));
        }
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(|e| e.to_string())?;
        // Left alone, wgpu panics on an error. Note the first one instead,
        // so the frame that meets it can hand back to the CPU painter.
        let trouble = Arc::new(OnceLock::new());
        let note = trouble.clone();
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            let _ = note.set(error.to_string());
        }));
        let note = trouble.clone();
        device.set_device_lost_callback(move |reason, why| {
            let _ = note.set(format!("device lost ({reason:?}): {why}"));
        });
        let module = device.create_shader_module(wgpu::include_wgsl!("gpu.wgsl"));
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4
        ];
        let buffers = [Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<Instance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &attributes,
        })];
        let blend = |src_factor, dst_factor| {
            let component = wgpu::BlendComponent {
                src_factor,
                dst_factor,
                operation: wgpu::BlendOperation::Add,
            };
            wgpu::BlendState {
                color: component,
                alpha: component,
            }
        };
        let pipeline = |entry: &str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        use wgpu::BlendFactor::{One, OneMinusSrcAlpha, SrcAlpha};
        // In the order of LIGHT, GLOW, VEIL and STAR.
        let pipelines = [
            pipeline("light", blend(One, One)),
            pipeline("glow", blend(One, One)),
            pipeline("veil", blend(One, OneMinusSrcAlpha)),
            pipeline("star", blend(SrcAlpha, OneMinusSrcAlpha)),
        ];
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let loader = Loader {
            light: pipelines[LIGHT].get_bind_group_layout(0),
            veil: pipelines[VEIL].get_bind_group_layout(0),
            device,
            queue,
            sampler,
        };
        let renderer = Self {
            adapter: format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type),
            format,
            loader,
            pipelines,
            trouble,
            limit: FRAME_LIMIT,
            instances: None,
            target: None,
            staged: Vec::new(),
            glows: Vec::new(),
            lights: Vec::new(),
            draws: Vec::new(),
        };
        Ok((renderer, adapter))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn loader(&self) -> &Loader {
        &self.loader
    }

    /// The first error the device reported, if any.
    #[allow(dead_code)]
    pub fn trouble(&self) -> Option<&str> {
        self.trouble.get().map(String::as_str)
    }

    /// Draw a small frame with every pipeline. The driver finishes setting
    /// them up on first use, and the first frame of a flight should not be
    /// the one that waits for that.
    pub fn warm(&mut self) -> Result<(), String> {
        let prim = |kind| Prim {
            kind,
            bounds: [0., 0., 8., 8.],
            origin: [4., 4., 4., 1.],
            texel: [0.25, 0., 0., 0.25],
            color: [1.; 4],
            extra: [1., 2., 0., 0.],
        };
        let tape = Tape {
            prims: [Kind::Light(0), Kind::Glow, Kind::Veil(1), Kind::Star]
                .map(prim)
                .to_vec(),
            textures: vec![
                self.loader.light(&[Raster::new([2, 2])]),
                self.loader.veil(&Raster::new([2, 2])),
            ],
            ..Tape::default()
        };
        self.limit = WARM_LIMIT;
        let drawn = self.render([64, 64], &tape);
        self.limit = FRAME_LIMIT;
        drawn?;
        self.target = None;
        Ok(())
    }

    /// Let go of a renderer that failed. Dropping the last queue waits for
    /// the GPU to finish, with no limit, and a GPU that has just kept a
    /// frame waiting may never finish. So one queue stays for the rest of
    /// the run and nothing waits.
    fn retire(self) {
        std::mem::forget(self.loader.queue.clone());
    }

    /// Additive light gives the same sum in any order, so group it by
    /// texture. Sheets and bright stars change what is behind them and keep
    /// their order. Instances in one draw blend in sequence.
    fn batch(&mut self, [w, h]: Size, tape: &Tape) {
        self.staged.clear();
        self.draws.clear();
        if self.lights.len() < tape.textures.len() {
            self.lights.resize_with(tape.textures.len(), Vec::new);
        }
        let (w, h) = (w as f32, h as f32);
        for prim in &tape.prims {
            let [left, top, right, bottom] = prim.bounds;
            let mut instance = [0.; 20];
            instance[..4].copy_from_slice(&[
                2. * left / w - 1.,
                1. - 2. * top / h,
                2. * right / w - 1.,
                1. - 2. * bottom / h,
            ]);
            instance[4..8].copy_from_slice(&prim.origin);
            instance[8..12].copy_from_slice(&prim.texel);
            instance[12..16].copy_from_slice(&prim.color);
            instance[16..].copy_from_slice(&prim.extra);
            let (pipeline, texture) = match prim.kind {
                Kind::Glow => {
                    self.glows.push(instance);
                    continue;
                }
                Kind::Light(place) => {
                    self.lights[place as usize].push(instance);
                    continue;
                }
                Kind::Veil(place) => (VEIL, Some(place)),
                Kind::Star => (STAR, None),
            };
            self.flush();
            let at = self.staged.len() as u32;
            self.staged.push(instance);
            match self.draws.last_mut() {
                Some(last) if last.pipeline == pipeline && last.texture == texture => last.end += 1,
                _ => self.draws.push(Draw {
                    pipeline,
                    texture,
                    start: at,
                    end: at + 1,
                }),
            }
        }
        self.flush();
    }

    /// Emit the additive light gathered since the last ordered primitive.
    fn flush(&mut self) {
        let mut emit = |pipeline, texture, instances: &mut Vec<Instance>| {
            if instances.is_empty() {
                return;
            }
            let start = self.staged.len() as u32;
            self.staged.append(instances);
            self.draws.push(Draw {
                pipeline,
                texture,
                start,
                end: self.staged.len() as u32,
            });
        };
        emit(GLOW, None, &mut self.glows);
        for (place, instances) in self.lights.iter_mut().enumerate() {
            emit(LIGHT, Some(place as u32), instances);
        }
    }

    fn target(&mut self, size: Size) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let device = &self.loader.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(size[0], size[1]),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let stride = (4 * size[0]).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(stride) * u64::from(size[1]),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.target = Some(Target {
            size,
            view: texture.create_view(&Default::default()),
            texture,
            readback,
            stride,
        });
    }

    /// Sort the tape into draws and hand the instances to the queue.
    pub fn stage(&mut self, size: Size, tape: &Tape) {
        self.batch(size, tape);
        let Loader { device, queue, .. } = &self.loader;
        let bytes: &[u8] = bytemuck::cast_slice(&self.staged);
        if self
            .instances
            .as_ref()
            .is_none_or(|b| b.size() < bytes.len() as u64)
        {
            self.instances = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (bytes.len() as u64).next_power_of_two().max(1 << 16),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(self.instances.as_ref().unwrap(), 0, bytes);
    }

    /// Encode the staged frame. Its tape must be the one that was staged.
    pub fn encode(&self, view: &wgpu::TextureView, tape: &Tape) -> wgpu::CommandEncoder {
        let mut encoder = self
            .loader
            .device
            .create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if let Some(instances) = &self.instances {
            pass.set_vertex_buffer(0, instances.slice(..));
        }
        for draw in &self.draws {
            pass.set_pipeline(&self.pipelines[draw.pipeline]);
            if let Some(place) = draw.texture {
                pass.set_bind_group(0, &tape.textures[place as usize].group, &[]);
            }
            pass.draw(0..4, draw.start..draw.end);
        }
        drop(pass);
        encoder
    }

    /// Draw one frame and wait for its pixels. After an error this
    /// renderer is of no further use.
    pub fn render(&mut self, size: Size, tape: &Tape) -> Result<(Raster<3>, Cost), String> {
        let start = Instant::now();
        self.stage(size, tape);
        self.target(size);
        let built = Instant::now();

        let Loader { device, queue, .. } = &self.loader;
        let target = self.target.as_ref().unwrap();
        let mut encoder = self.encode(&target.view, tape);
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &target.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(target.stride),
                    rows_per_image: Some(size[1]),
                },
            },
            extent(size[0], size[1]),
        );
        // Wait for this frame alone. The portrait worker may be sending a
        // texture of its own.
        let submission_index = queue.submit([encoder.finish()]);
        let submitted = Instant::now();

        let slice = target.readback.slice(..);
        let note = self.trouble.clone();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            if let Err(why) = result {
                let _ = note.set(why.to_string());
            }
        });
        device
            .poll(wgpu::PollType::Wait {
                submission_index,
                timeout: Some(self.limit),
            })
            .map_err(|why| why.to_string())?;
        if let Some(why) = self.trouble.get() {
            return Err(why.clone());
        }
        let mapped = Instant::now();

        let mut image = Raster::new(size);
        {
            let data = slice.get_mapped_range().map_err(|why| why.to_string())?;
            let width = size[0] as usize;
            for (row, out) in data
                .chunks_exact(target.stride as usize)
                .zip(image.pixels.chunks_exact_mut(width))
            {
                for (dst, src) in out.iter_mut().zip(row.as_chunks::<4>().0) {
                    *dst = [src[0], src[1], src[2]];
                }
            }
        }
        target.readback.unmap();
        let cost = Cost {
            draws: self.draws.len(),
            build: built - start,
            submit: submitted - built,
            wait: mapped - submitted,
            copy: mapped.elapsed(),
        };
        Ok((image, cost))
    }
}

enum Stage {
    Pending,
    /// The frame thread takes the renderer. The loader stays for the
    /// worker. The time is when the device could first paint.
    Ready(Loader, Option<Box<Renderer>>, Instant),
    Off(String),
}

/// Where the device thread leaves its result. The frame thread looks and
/// never waits. The portrait worker may wait a little, since a portrait is
/// not due for seconds and should arrive with its texture made.
pub struct Gate {
    stage: Mutex<Stage>,
    settled: Condvar,
}

impl Gate {
    /// A gate for a renderer that is already here and stays with its owner.
    #[allow(dead_code)]
    pub fn open(loader: Loader) -> Arc<Self> {
        Arc::new(Self {
            stage: Mutex::new(Stage::Ready(loader, None, Instant::now())),
            settled: Condvar::new(),
        })
    }

    fn settle(&self, stage: Stage) {
        *self.stage.lock().expect("the gate") = stage;
        self.settled.notify_all();
    }

    /// The loader, after at most `limit` for a device still on its way.
    pub fn loader(&self, limit: Duration) -> Option<Loader> {
        let stage = self.stage.lock().expect("the gate");
        let (stage, _) = self
            .settled
            .wait_timeout_while(stage, limit, |stage| matches!(stage, Stage::Pending))
            .expect("the gate");
        match &*stage {
            Stage::Ready(loader, ..) => Some(loader.clone()),
            _ => None,
        }
    }
}

/// The field's GPU painter: a device on its way, a renderer, or neither.
pub struct Live {
    gate: Arc<Gate>,
    since: Instant,
    renderer: Option<Box<Renderer>>,
    tape: Tape,
    // The traversal measures against a frame and, while recording, never
    // draws on it.
    unused: Raster<3>,
    stats: GpuStats,
    /// Why there is no renderer, once that is known.
    #[cfg_attr(not(test), allow(dead_code))]
    pub trouble: Option<String>,
}

impl Live {
    /// Start making a device on a thread of its own. Painting never waits
    /// for it.
    pub fn start() -> Self {
        let gate = Arc::new(Gate {
            stage: Mutex::new(Stage::Pending),
            settled: Condvar::new(),
        });
        let theirs = gate.clone();
        let spawned = thread::Builder::new()
            .name("hubble-gpu".to_owned())
            .spawn(move || {
                // Settle either way, so nobody waits for a device that
                // never comes.
                let made = panic::catch_unwind(|| {
                    let mut renderer = Renderer::new()?;
                    // A panic in the first draw must not unwind past
                    // `retire`, or the queue would go while work is queued.
                    let warmed = panic::catch_unwind(panic::AssertUnwindSafe(|| renderer.warm()))
                        .unwrap_or_else(|_| Err("the first draw panicked".to_owned()));
                    match warmed {
                        Ok(()) => Ok(renderer),
                        Err(why) => {
                            renderer.retire();
                            Err(why)
                        }
                    }
                });
                theirs.settle(match made {
                    Ok(Ok(renderer)) => {
                        let loader = renderer.loader.clone();
                        Stage::Ready(loader, Some(Box::new(renderer)), Instant::now())
                    }
                    Ok(Err(why)) => Stage::Off(why),
                    Err(_) => Stage::Off("the device thread panicked".to_owned()),
                });
            });
        if let Err(why) = spawned {
            gate.settle(Stage::Off(why.to_string()));
        }
        Self::waiting(gate)
    }

    /// A painter whose device, if any, will arrive through `gate`.
    fn waiting(gate: Arc<Gate>) -> Self {
        Self {
            gate,
            since: Instant::now(),
            renderer: None,
            tape: Tape::default(),
            unused: Raster::new([0, 0]),
            stats: GpuStats::default(),
            trouble: None,
        }
    }

    pub fn gate(&self) -> Arc<Gate> {
        self.gate.clone()
    }

    pub fn stats(&self) -> GpuStats {
        self.stats
    }

    /// Take the renderer if it has arrived.
    fn arrive(&mut self) {
        if self.renderer.is_some() || self.stats.failed != 0 {
            return;
        }
        match &mut *self.gate.stage.lock().expect("the gate") {
            Stage::Pending => {}
            Stage::Ready(_, renderer, at) => {
                self.renderer = renderer.take();
                self.stats.ready = at.duration_since(self.since);
            }
            Stage::Off(why) => {
                self.stats.failed = NO_DEVICE;
                self.trouble = Some(why.clone());
            }
        }
    }

    /// Paint one frame if there is a renderer. `walk` runs the field's
    /// traversal over a frame of this size. A `None` leaves the frame to
    /// the CPU painter, which then walks the field again.
    pub fn frame(&mut self, size: Size, walk: impl FnOnce(&mut Raster<3>)) -> Option<Raster<3>> {
        self.arrive();
        let renderer = self.renderer.as_deref_mut()?;
        if self.unused.size != size {
            self.unused = Raster::new(size);
        }
        tap::start(&renderer.loader, std::mem::take(&mut self.tape));
        walk(&mut self.unused);
        self.tape = tap::finish();
        self.stats.loads += self.tape.loads;
        self.stats.load_time += self.tape.load_time;
        // Some backends panic when a device is lost during the wait.
        let tape = &self.tape;
        let painted = panic::catch_unwind(panic::AssertUnwindSafe(|| renderer.render(size, tape)))
            .unwrap_or_else(|_| Err("the GPU painter panicked".to_owned()));
        match painted {
            Ok((image, cost)) => {
                self.stats.frames += 1;
                self.stats.wait += cost.wait;
                Some(image)
            }
            Err(why) => {
                self.fail(why);
                None
            }
        }
    }

    /// Leave every later frame to the CPU painter.
    fn fail(&mut self, why: String) {
        if let Some(renderer) = self.renderer.take() {
            renderer.retire();
        }
        // The frame's textures go now. The gate stops the worker from
        // making ones nobody will draw.
        self.tape = Tape::default();
        self.stats.failed = LOST;
        self.gate.settle(Stage::Off(why.clone()));
        self.trouble = Some(why);
    }

    /// Destroy the device under the renderer, as a lost device would be.
    #[cfg(test)]
    pub fn break_device(&self) {
        if let Some(renderer) = &self.renderer {
            renderer.loader.device.destroy();
        }
    }

    /// Give frames no time, so the next one is late.
    #[cfg(test)]
    fn rush(&mut self) {
        if let Some(renderer) = &mut self.renderer {
            renderer.limit = Duration::ZERO;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No device, as on a host without a GPU. The CPU keeps every frame,
    /// the field is not walked for nothing and the worker is not kept
    /// waiting. This needs no GPU.
    #[test]
    fn without_a_device_the_cpu_keeps_every_frame() {
        let gate = Arc::new(Gate {
            stage: Mutex::new(Stage::Pending),
            settled: Condvar::new(),
        });
        let mut live = Live::waiting(gate.clone());
        let mut walks = 0;

        // Still on its way: the frame goes to the CPU without a failure,
        // and the worker's wait ends at its limit.
        assert!(live.frame([8, 8], |_| walks += 1).is_none());
        assert_eq!(live.stats().failed, 0);
        assert!(gate.loader(Duration::from_millis(1)).is_none());

        gate.settle(Stage::Off("no adapter".to_owned()));
        let asked = Instant::now();
        assert!(gate.loader(Duration::from_secs(60)).is_none());
        assert!(asked.elapsed() < Duration::from_secs(10));
        for _ in 0..2 {
            assert!(live.frame([8, 8], |_| walks += 1).is_none());
        }
        assert_eq!(walks, 0);
        let stats = live.stats();
        assert_eq!((stats.frames, stats.failed), (0, NO_DEVICE));
        assert_eq!(live.trouble.as_deref(), Some("no adapter"));
    }

    /// A late frame goes to the CPU at once. It must not then wait for the
    /// GPU to finish what is queued, and neither may the worker.
    #[test]
    #[ignore = "needs a GPU"]
    fn a_late_frame_does_not_wait_for_the_gpu() {
        use std::sync::atomic::{AtomicBool, Ordering};

        let mut live = Live::start();
        let loader = live.gate.loader(Duration::from_secs(10)).expect("a device");
        assert!(live.frame([64, 64], |_| {}).is_some());

        // Queue plenty of work ahead of the next frame.
        let device = loader.device.clone();
        let done = Arc::new(AtomicBool::new(false));
        let side = 4096;
        let sheet = || {
            device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: extent(side, side),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        let (from, to) = (sheet(), sheet());
        let mut encoder = device.create_command_encoder(&Default::default());
        for _ in 0..600 {
            encoder.copy_texture_to_texture(
                from.as_image_copy(),
                to.as_image_copy(),
                extent(side, side),
            );
        }
        loader.queue.submit([encoder.finish()]);
        let flag = done.clone();
        loader
            .queue
            .on_submitted_work_done(move || flag.store(true, Ordering::Relaxed));
        // The test's own queue must not be the one that outlives the frame.
        drop(loader);

        live.rush();
        let asked = Instant::now();
        assert!(live.frame([64, 64], |_| {}).is_none());
        let frame = asked.elapsed();
        let asked = Instant::now();
        assert!(live.gate.loader(Duration::from_millis(5)).is_none());
        let worker = asked.elapsed();
        let _ = device.poll(wgpu::PollType::Poll);
        assert!(
            !done.load(Ordering::Relaxed),
            "the frame waited for the GPU"
        );
        assert_eq!(live.stats().failed, LOST);
        assert!(live.frame([64, 64], |_| {}).is_none());

        let asked = Instant::now();
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("the queued work");
        assert!(done.load(Ordering::Relaxed));
        eprintln!(
            "the late frame returned after {:.2} ms and the worker's look after {:.2} ms; \
             the GPU needed {:.0} ms more; {}",
            frame.as_secs_f64() * 1e3,
            worker.as_secs_f64() * 1e3,
            asked.elapsed().as_secs_f64() * 1e3,
            live.trouble.as_deref().unwrap_or("no reason given"),
        );
    }
}
