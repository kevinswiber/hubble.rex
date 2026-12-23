//! Exploration only. Record what the field painter draws, replay that list
//! on a GPU and read the frame back. The comparison lives in the field's
//! tests. Nothing here reaches the saver itself.
use crate::{camera::Size, raster::Raster};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// Address of a texture's first level and a fingerprint of its contents, in
/// case a later portrait reuses the allocation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key(usize, u64);

#[derive(Clone, Copy)]
pub enum Kind {
    Light(Key),
    Glow,
    Veil(Key),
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

/// RGBA levels of a texture the renderer has not seen, largest first.
pub struct Source {
    pub veil: bool,
    pub levels: Vec<(u32, Vec<u8>)>,
}

pub mod tap {
    use super::{Key, Kind, Prim, Source};
    use crate::{
        raster::{Mipmaps, Raster},
        scene::Pose,
    };
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    pub struct Tape {
        pub prims: Vec<Prim>,
        pub sources: Vec<(Key, Source)>,
    }

    #[derive(Default)]
    struct State {
        tape: Tape,
        // Textures met in this frame, by address. A handful at most.
        frame: Vec<(usize, Key)>,
        // Textures already handed to this thread's one renderer.
        known: Vec<Key>,
    }

    thread_local! {
        /// While set, record each call and skip the CPU's own drawing.
        static ON: Cell<bool> = const { Cell::new(false) };
        static STATE: RefCell<State> = RefCell::default();
    }

    /// Pass the previous list back to reuse its allocation.
    pub fn start(mut reuse: Vec<Prim>) {
        reuse.clear();
        STATE.with_borrow_mut(|s| {
            s.tape.prims = reuse;
            s.frame.clear();
        });
        ON.set(true);
    }

    pub fn finish() -> Tape {
        ON.set(false);
        STATE.with_borrow_mut(|s| std::mem::take(&mut s.tape))
    }

    /// Hand every texture over again. A new renderer has none of them.
    pub fn forget() {
        STATE.with_borrow_mut(|s| s.known.clear());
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
        fn key(&mut self, pixels: &[u8], source: impl FnOnce() -> Source) -> Key {
            let address = pixels.as_ptr() as usize;
            if let Some(&(_, key)) = self.frame.iter().find(|(a, _)| *a == address) {
                return key;
            }
            let mut hash = 0xcbf2_9ce4_8422_2325 ^ pixels.len() as u64;
            for &byte in pixels.iter().step_by((pixels.len() / 251).max(1)) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
            let key = Key(address, hash);
            self.frame.push((address, key));
            if !self.known.contains(&key) {
                self.known.push(key);
                self.tape.sources.push((key, source()));
            }
            key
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

    fn rgba(rgb: &[[u8; 3]]) -> Vec<u8> {
        rgb.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect()
    }

    pub fn light(pose: Pose, maps: &Mipmaps, rgb: [f32; 3]) -> bool {
        record(|state| {
            let levels = maps.levels();
            let side = levels[0].size[0];
            let key = state.key(levels[0].pixels.as_flattened(), || Source {
                veil: false,
                levels: levels
                    .iter()
                    .map(|l| (l.size[0], rgba(&l.pixels)))
                    .collect(),
            });
            let level = (side as f32 / (2. * pose.radius))
                .log2()
                .clamp(0., (levels.len() - 1) as f32);
            Prim {
                kind: Kind::Light(key),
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

    pub fn veil(pose: Pose, sheet: &Raster<4>, fade: f32, light: [f32; 3]) -> bool {
        record(|state| {
            let side = sheet.size[0];
            let key = state.key(sheet.pixels.as_flattened(), || Source {
                veil: true,
                levels: vec![(side, sheet.pixels.as_flattened().to_vec())],
            });
            Prim {
                kind: Kind::Veil(key),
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

struct Draw {
    pipeline: usize,
    texture: Option<Key>,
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

/// Elapsed time on the calling thread for each part of one frame.
#[derive(Clone, Copy, Default)]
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
    pub adapter: String,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipelines: [wgpu::RenderPipeline; 4],
    sampler: wgpu::Sampler,
    textures: HashMap<Key, wgpu::BindGroup>,
    instances: Option<wgpu::Buffer>,
    target: Option<Target>,
    staged: Vec<Instance>,
    glows: Vec<Instance>,
    lights: Vec<(Key, Vec<Instance>)>,
    draws: Vec<Draw>,
}

impl Renderer {
    /// One per thread. The tap remembers which textures it has handed over.
    pub fn new() -> Result<Self, String> {
        tap::forget();
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter =
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
                .map_err(|e| e.to_string())?;
        let info = adapter.get_info();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
                .map_err(|e| e.to_string())?;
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
                        format: FORMAT,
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
        Ok(Self {
            adapter: format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type),
            device,
            queue,
            pipelines,
            sampler,
            textures: HashMap::new(),
            instances: None,
            target: None,
            staged: Vec::new(),
            glows: Vec::new(),
            lights: Vec::new(),
            draws: Vec::new(),
        })
    }

    /// Textures stay for the life of the renderer. A real port would
    /// release a portrait with its galaxy.
    pub fn upload(&mut self, key: Key, source: &Source) {
        let extent = |side| wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent(source.levels[0].0),
            mip_level_count: source.levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for (level, (side, pixels)) in source.levels.iter().enumerate() {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(4 * side),
                    rows_per_image: Some(*side),
                },
                extent(*side),
            );
        }
        let view = texture.create_view(&Default::default());
        let pipeline = &self.pipelines[if source.veil { VEIL } else { LIGHT }];
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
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
        self.textures.insert(key, group);
    }

    /// Additive light gives the same sum in any order, so group it by
    /// texture. Sheets and bright stars change what is behind them and keep
    /// their order. Instances in one draw blend in sequence.
    fn batch(&mut self, [w, h]: Size, prims: &[Prim]) {
        self.staged.clear();
        self.draws.clear();
        let (w, h) = (w as f32, h as f32);
        for prim in prims {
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
                Kind::Light(key) => {
                    let index = match self.lights.iter().position(|(k, _)| *k == key) {
                        Some(index) => index,
                        None => {
                            self.lights.push((key, Vec::new()));
                            self.lights.len() - 1
                        }
                    };
                    self.lights[index].1.push(instance);
                    continue;
                }
                Kind::Veil(key) => (VEIL, Some(key)),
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
        for (key, instances) in &mut self.lights {
            emit(LIGHT, Some(*key), instances);
        }
    }

    fn target(&mut self, size: Size) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let stride = (4 * size[0]).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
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

    /// Draw one frame and wait for its pixels.
    pub fn render(&mut self, size: Size, prims: &[Prim]) -> (Raster<3>, Cost) {
        let start = Instant::now();
        self.batch(size, prims);
        self.target(size);
        let bytes: &[u8] = bytemuck::cast_slice(&self.staged);
        if self
            .instances
            .as_ref()
            .is_none_or(|b| b.size() < bytes.len() as u64)
        {
            self.instances = Some(self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (bytes.len() as u64).next_power_of_two().max(1 << 16),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let instances = self.instances.as_ref().unwrap();
        self.queue.write_buffer(instances, 0, bytes);
        let built = Instant::now();

        let target = self.target.as_ref().unwrap();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_vertex_buffer(0, instances.slice(..));
            for draw in &self.draws {
                pass.set_pipeline(&self.pipelines[draw.pipeline]);
                if let Some(key) = draw.texture {
                    pass.set_bind_group(0, &self.textures[&key], &[]);
                }
                pass.draw(0..4, draw.start..draw.end);
            }
        }
        let extent = wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        };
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
            extent,
        );
        self.queue.submit([encoder.finish()]);
        let submitted = Instant::now();

        let slice = target.readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |result| {
            result.expect("map the frame");
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("wait for the frame");
        let mapped = Instant::now();

        let mut image = Raster::new(size);
        {
            let data = slice.get_mapped_range().expect("read the frame");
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
        (image, cost)
    }
}
