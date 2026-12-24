//! The endless field. Resizing leaves the camera, population schedule and
//! textures intact. Nothing here needs a terminal or a Rex session.
mod course;
mod journey;
mod passage;
mod sky;
#[cfg(test)]
mod tests;

use self::{
    course::Course,
    journey::{Group, Journey, Portrait},
    sky::Sky,
};
use crate::{
    camera::Size,
    catalog::Kind,
    config::FieldOptions,
    raster::{Mipmaps, Raster},
    scene::Pose,
};
use std::thread::{self, JoinHandle};

const PORTRAIT_LIMIT: usize = 5;
const BLEND_BEFORE_ENTRY: f64 = 6.;
/// How long a finished portrait waits for a GPU device still on its way.
#[cfg(feature = "gpu")]
const DEVICE_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

pub struct Field {
    options: FieldOptions,
    course: Course,
    sky: Sky,
    journey: Journey,
    first: bool,
    painting: Option<JoinHandle<(u64, Mipmaps)>>,
    /// Set by `gpu=1`. The CPU painter draws every frame this declines.
    #[cfg(feature = "gpu")]
    gpu: Option<crate::gpu::Live>,
    /// Where a new portrait finds the device to make its texture on.
    #[cfg(feature = "gpu")]
    gate: Option<std::sync::Arc<crate::gpu::Gate>>,
}

impl Field {
    pub fn new(seed: u64, options: FieldOptions) -> Self {
        Self {
            options,
            course: Course::new(seed, &options),
            sky: Sky::new(seed, &options),
            journey: Journey::new(seed, &options),
            first: true,
            painting: None,
            #[cfg(feature = "gpu")]
            gpu: None,
            #[cfg(feature = "gpu")]
            gate: None,
        }
    }

    /// Paint on a GPU once its device is ready. Until then, and if the
    /// device fails, the CPU paints.
    #[cfg(feature = "gpu")]
    pub fn use_gpu(&mut self) {
        let live = crate::gpu::Live::start();
        self.gate = Some(live.gate());
        self.gpu = Some(live);
    }

    /// Make portrait textures for a renderer that someone else drives.
    #[cfg(feature = "gpu")]
    #[allow(dead_code)]
    pub fn share(&mut self, gate: std::sync::Arc<crate::gpu::Gate>) {
        self.gate = Some(gate);
    }

    /// Record one frame for that renderer. Call this between `tap::start`
    /// and `tap::finish`, when no primitive touches the CPU's pixels.
    #[cfg(feature = "gpu")]
    #[allow(dead_code)]
    pub fn record(&mut self, size: Size, at: f64) {
        self.step(at);
        let mut unused = Raster {
            size,
            pixels: Vec::new(),
        };
        self.layers(&mut unused, at, || {});
    }

    #[cfg(feature = "gpu")]
    pub fn gpu_stats(&self) -> crate::trace::GpuStats {
        self.gpu.as_ref().map(|gpu| gpu.stats()).unwrap_or_default()
    }

    /// Walk the field without drawing and replay the list on the GPU.
    #[cfg(feature = "gpu")]
    fn replay(&mut self, size: Size, at: f64) -> Option<Raster<3>> {
        let mut gpu = self.gpu.take()?;
        let frame = gpu.frame(size, |unused| self.layers(unused, at, || {}));
        self.gpu = Some(gpu);
        frame
    }

    pub fn draw(&mut self, size: Size, at: f64, crowd_fade: f32) -> Raster<3> {
        self.sky.crowd_fade = crowd_fade;
        self.step(at);
        #[cfg(feature = "gpu")]
        if let Some(frame) = self.replay(size, at) {
            return frame;
        }
        self.render(size, at)
    }

    fn step(&mut self, at: f64) {
        self.course.advance(at, &self.options);
        self.journey.advance(at, &self.options);
        self.prepare(at);
    }

    fn render(&mut self, size: Size, at: f64) -> Raster<3> {
        let mut view = Raster::new(size);
        self.layers(&mut view, at, || {});
        view
    }

    fn layers(&mut self, view: &mut Raster<3>, at: f64, mut mark: impl FnMut()) {
        self.sky.draw(view, &self.course, at, &self.options);
        mark();
        for g in self.journey.groups.iter().rev() {
            g.draw(&self.sky, view, &self.course, at, &self.options);
        }
        mark();
        for g in self.journey.groups.iter().rev() {
            g.passage(&self.sky, view, &self.course, at, &self.options);
        }
        mark();
        self.sky.stars(view, &self.course, at, &self.options);
    }

    /// Paint the initial group together, then one thumbnail per tick while
    /// new groups are out of sight. After a jump, use the shared image for
    /// any already visible host to avoid popping in a different thumbnail.
    fn previews(&mut self, at: f64) {
        let relief = self.options.relief;
        let first = std::mem::take(&mut self.first);
        for hero in self
            .journey
            .groups
            .iter_mut()
            .filter(|g| first || g.entry - at >= journey::FADE_IN)
            .flat_map(|g| &mut g.members)
            .filter(|h| h.preview.is_none())
            .take(if first { 12 } else { 1 })
        {
            hero.preview = Some(Mipmaps::new(hero.kind.paint(hero.seed, 96, relief)));
        }
    }

    /// The expensive portrait runs separately and never owns terminal
    /// state. Dismissal need not wait for an unfinished portrait.
    fn prepare(&mut self, at: f64) {
        self.previews(at);
        if let Some(job) = self.painting.take_if(|j| j.is_finished()) {
            let (seed, image) = job.join().expect("galaxy painter failed");
            self.install(at, seed, image);
        }
        if self.painting.is_none()
            && let Some(job) = self.request(at)
        {
            self.painting = Some(thread::spawn(move || job.paint()));
        }
    }

    fn install(&mut self, at: f64, seed: u64, image: Mipmaps) {
        // The camera may have skipped past the requested group.
        for g in &mut self.journey.groups {
            if let Some(hero) = g.members.iter_mut().find(|h| h.seed == seed) {
                hero.portrait = Some(Portrait {
                    image,
                    since: (g.entry - BLEND_BEFORE_ENTRY).max(at),
                });
                break;
            }
        }
    }

    fn request(&self, at: f64) -> Option<Painting> {
        // Limit full-resolution memory even when space is very short.
        // A galaxy without a detailed portrait keeps its preview.
        let groups = &self.journey.groups;
        if groups
            .iter()
            .flat_map(|g| &g.members)
            .filter(|h| h.portrait.is_some())
            .count()
            >= PORTRAIT_LIMIT
        {
            return None;
        }
        // Preparation costs wall time. Allow one second per slot and a
        // spare tick at 1 Hz, then blend on the camera clock. Cap the
        // horizon so fast flights never tie up slots more than 16 camera
        // seconds before entry.
        let budget = (PORTRAIT_LIMIT + 1) as f64 * self.options.speed;
        let horizon = (BLEND_BEFORE_ENTRY + budget).min(16.);
        let hero = groups
            .iter()
            .filter(|g| g.entry <= at + horizon && g.entry > at - 2.)
            .flat_map(|g| &g.members)
            .find(|h| h.portrait.is_none())?;
        Some(Painting {
            kind: hero.kind,
            seed: hero.seed,
            side: [1024, 1280, 1536][self.options.detail],
            relief: self.options.relief,
            #[cfg(feature = "gpu")]
            gate: self.gate.clone(),
        })
    }
}

struct Painting {
    kind: Kind,
    seed: u64,
    side: u32,
    relief: f32,
    #[cfg(feature = "gpu")]
    gate: Option<std::sync::Arc<crate::gpu::Gate>>,
}

impl Painting {
    fn paint(self) -> (u64, Mipmaps) {
        let image = Mipmaps::new(self.kind.paint(self.seed, self.side, self.relief));
        // Make the portrait's texture here, where no frame waits for it.
        #[cfg(feature = "gpu")]
        if let Some(loader) = self.gate.and_then(|gate| gate.loader(DEVICE_WAIT)) {
            image.texture().get_or_init(|| loader.light(image.levels()));
            loader.flush();
        }
        (self.seed, image)
    }
}

// Separate reproducible streams for each population, independent of culling.
fn stream(seed: u64, index: u64) -> u64 {
    let mut x = seed.wrapping_add(index.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

fn light(view: &mut Raster<3>, pose: Pose, maps: &Mipmaps, tint: [f32; 3], gain: f32) {
    if gain <= 0. {
        return;
    }
    let [x, y] = pose.center;
    let [w, h] = view.size.map(|n| n as f32);
    if x + pose.radius < 0. || y + pose.radius < 0. || x - pose.radius >= w || y - pose.radius >= h
    {
        return;
    }
    let rgb = tint.map(|c| c * gain);
    #[cfg(feature = "gpu")]
    if crate::gpu::tap::light(pose, maps, rgb) {
        return;
    }
    let tex = maps.for_radius(pose.radius);
    pose.sample(&tex, view.size, |idx, src| {
        for (k, dst) in view.pixels[idx].iter_mut().enumerate() {
            *dst = dst.saturating_add((f32::from(src[k]) * rgb[k] + 0.5) as u8);
        }
    });
}
