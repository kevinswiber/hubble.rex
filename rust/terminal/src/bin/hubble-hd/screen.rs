//! The field on a Metal layer, for the macOS screensaver. It replays the
//! same draw list as `gpu=1` and presents it, so nothing is read back.
use crate::{
    camera::Size,
    config::{Config, SceneKind},
    field::Field,
    gpu::{Gate, Renderer, Tape, tap},
};
use std::ffi::c_void;
use wgpu::CurrentSurfaceTexture::{Lost, Occluded, Outdated, Suboptimal, Success, Timeout};

/// The painter's bytes are already encoded for display, so the target must
/// not encode them again. A Metal layer doesn't take the terminal's RGBA.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

pub struct Screen {
    surface: wgpu::Surface<'static>,
    layout: wgpu::SurfaceConfiguration,
    renderer: Renderer,
    field: Field,
    speed: f64,
    tape: Tape,
}

impl Screen {
    /// # Safety
    /// `layer` must point to a `CAMetalLayer`. The surface retains it.
    pub unsafe fn open(
        layer: *mut c_void,
        [width, height]: Size,
        config: Config,
    ) -> Result<Self, String> {
        let SceneKind::Field(options) = config.scene else {
            return Err("the screensaver only plays scene=field".to_owned());
        };
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let target = wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer);
        let surface =
            unsafe { instance.create_surface_unsafe(target) }.map_err(|e| e.to_string())?;
        let (mut renderer, adapter) = Renderer::on(&instance, Some(&surface), FORMAT)?;
        renderer.warm()?;
        let mut layout = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or("the GPU can't draw on this layer")?;
        layout.format = FORMAT;
        layout.color_space = wgpu::SurfaceColorSpace::Srgb;
        layout.present_mode = wgpu::PresentMode::Fifo;
        layout.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
        surface.configure(&renderer.loader().device, &layout);

        let mut field = Field::new(config.seed, options);
        field.share(Gate::open(renderer.loader().clone()));
        Ok(Self {
            surface,
            layout,
            renderer,
            field,
            speed: options.speed,
            tape: Tape::default(),
        })
    }

    pub fn adapter(&self) -> &str {
        &self.renderer.adapter
    }

    pub fn resize(&mut self, [width, height]: Size) {
        let (width, height) = (width.max(1), height.max(1));
        if (self.layout.width, self.layout.height) != (width, height) {
            (self.layout.width, self.layout.height) = (width, height);
            self.configure();
        }
    }

    fn configure(&self) {
        self.surface
            .configure(&self.renderer.loader().device, &self.layout);
    }

    /// Draw the field as it is `elapsed` seconds into the flight. False
    /// means the layer had nowhere to put this frame. Try the next one.
    pub fn draw(&mut self, elapsed: f64) -> Result<bool, String> {
        let size = [self.layout.width, self.layout.height];
        // Walk the field first. A drawable is one of three, so hold it for
        // no longer than it takes to encode.
        tap::start(self.renderer.loader(), std::mem::take(&mut self.tape));
        self.field.record(size, elapsed * self.speed);
        self.tape = tap::finish();
        let frame = match self.surface.get_current_texture() {
            Success(frame) => frame,
            Suboptimal(_) | Outdated => {
                self.configure();
                return Ok(false);
            }
            Timeout | Occluded => return Ok(false),
            Lost => return Err("the layer's surface was lost".to_owned()),
            _ => return Err(self.trouble("the layer refused a frame")),
        };
        self.renderer.stage(size, &self.tape);
        let view = frame.texture.create_view(&Default::default());
        let commands = self.renderer.encode(&view, &self.tape).finish();
        let queue = &self.renderer.loader().queue;
        queue.submit([commands]);
        queue.present(frame);
        match self.renderer.trouble() {
            Some(why) => Err(why.to_owned()),
            None => Ok(true),
        }
    }

    fn trouble(&self, otherwise: &str) -> String {
        self.renderer.trouble().unwrap_or(otherwise).to_owned()
    }
}
