use crate::catalog::Selection;
use crate::palette::PaletteKind;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const HELP: &str =
    "hubble-hd [key=value ...] [--overlay] [--stats | --trace [--mark-poses] [--stored-blocks]]

Rust flights for a Kitty graphics terminal. Press a key or click to exit.
  mode=dense|retained|filtered|hybrid
    dense (default) or retained  Move a crop over a double or regular sky grid
    filtered                    Sample the whole view at fractional positions
    hybrid                      Dense sky, up to 20 spiral poses per simulation second
  format=zlib|png|png8|shm|shm-zlib|shm-png8|auto
                                Default zlib, row edits always zlib
    png8                        Indexed PNG with a fixed palette (filtered only)
    shm                         Local raw pixels (filtered, macOS/Linux, trust=0, mbps=0)
    shm-zlib                    Local zlib pixels (same restrictions as shm)
    shm-png8                    Local indexed PNG (same restrictions as shm)
    auto                        Filtered tries shm, PNG, then zlib at startup
                                mbps skips shm. trust=1 or other modes use zlib.
  palette=standard|compact|gradient   Explicit format=png8 only
                                Standard 256 colors (default), compact 120,
                                gradient adds shades in smooth areas (252)
  scene=field                   Endless Hubble field (filtered, auto, 0.375, seed=0)
  scene=flight|stars|pass       Study one spiral (default), stars or a fixed pass
  fps=60                        Target ticks per second (1..60)
  battery=0                     1 caps fps at 30 on host battery (macOS, Windows)
  seconds=24.3                  Optional run time after probes (default unlimited)
  adaptive=0                    1 permits half-rate updates under load (filtered)
    adaptive=crowd              First fade half the distant galaxies (field only)
  place_ms=0                    Earliest placement after a tick, in whole ms
                                PNG8, fixed rate, mbps=0, up to half a period
  scale=0.5                     Painting resolution (field 0.125..1, others 0.25..1)
  speed=1                       Camera speed (0.05..4)
  seed=3                        Unsigned seed for the study scenes
  mbps=0                        Pace image data in megabits/s (0 off, minimum 1)
  trust=0                       1 skips the probe (required outside Unix)
  Field settings (scene=field):
    seed=0                      New seed on each run. Set a positive number to replay
    only=pair,ring              Big galaxy kinds (default all)
      spiral                    grand, pinwheel, barred, woolly, golden, ringed, pale
      other kinds               pair, edge, lenticular, giant, irregular, sombrero,
                                ring, cluster, dwarf, stripped
    space=1 group=3             Interval multiplier and maximum group size
    pass_near=0.5 pass_far=0.6  Closest approach in galaxy radii
    wander=0.5 hold=30 swing=10 Heading range and average durations in seconds
    turn=1 turn_at=0.07         Rotation and starting radius in pane heights
    through=1 enter=0.42        Nearby stars, entry radius. through=0 skips passage
    gas=1.8 relief=1 detail=2   Gas, light on dust lanes and texture detail (0..2)
    companions=1 novae=10       Satellites and target supernovae per minute
    crowd=1 stars=5             Distant galaxies and foreground stars
    gpu=0                       1 paints on the GPU. A trial, in --features gpu builds
  --stats                       Print transfer, sender cadence and timing totals on exit
  --trace                       First 3600 ticks as CSV on exit (2>flight.csv, macOS/Linux)
  --stored-blocks               Test uncompressed zlib blocks (--trace, format=shm-zlib)
  --overlay                     Show pose and elapsed sender time (filtered, mbps=0)
  --mark-poses                  Draw a machine-readable pose (--trace, filtered, mbps=0)
  rex-plugin                    Serve blocks to Rex, which starts this (first word, not Windows)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Retained,
    Dense,
    Filtered,
    Hybrid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zlib,
    Png,
    Png8,
    Shm,
    ShmZlib,
    ShmPng8,
    Auto,
}

impl Format {
    pub fn is_shared(self) -> bool {
        matches!(self, Self::Shm | Self::ShmZlib | Self::ShmPng8)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Zlib => "zlib",
            Self::Png => "png",
            Self::Png8 => "png8",
            Self::Shm => "shm",
            Self::ShmZlib => "shm-zlib",
            Self::ShmPng8 => "shm-png8",
            Self::Auto => "auto",
        }
    }
}

/// Parameters of the continuously populated field. The controlled flights
/// reject these settings at parse time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldOptions {
    /// Camera seconds per elapsed second. Star lifetimes follow camera time.
    /// Rotation rates use elapsed time even during slow flight.
    pub speed: f64,
    pub space: f64,
    pub group: usize,
    pub pass_near: f32,
    pub pass_far: f32,
    pub wander: f64,
    pub hold: f64,
    pub swing: f64,
    pub turn: f32,
    pub turn_at: f32,
    pub through: f32,
    pub enter: f32,
    pub gas: f32,
    pub relief: f32,
    pub companions: f32,
    pub novae: f64,
    pub detail: usize,
    pub crowd: f32,
    pub stars: usize,
    pub only: Selection,
}

impl Default for FieldOptions {
    fn default() -> Self {
        Self {
            speed: 1.,
            space: 1.,
            group: 3,
            pass_near: 0.5,
            pass_far: 0.6,
            wander: 0.5,
            hold: 30.,
            swing: 10.,
            turn: 1.,
            turn_at: 0.07,
            through: 1.,
            enter: 0.42,
            gas: 1.8,
            relief: 1.,
            companions: 1.,
            novae: 10.,
            detail: 2,
            crowd: 1.,
            stars: 5,
            only: Selection::default(),
        }
    }
}

impl FieldOptions {
    fn set(&mut self, key: &str, value: &str) -> Result<(), String> {
        if key == "only" {
            self.only = Selection::parse(value)?;
            return Ok(());
        }
        let bad = || format!("invalid field setting {key}={value} (see --help)");
        let n = value
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(bad)?;
        // As in Lua, clamp user settings. Also bound the working set for
        // extreme inputs before turning density or duration into a count.
        match key {
            "space" => self.space = n.clamp(0.05, 1e6),
            "group" => self.group = n.clamp(1., 12.) as usize,
            "pass_near" => self.pass_near = n.clamp(0., 1e3) as f32,
            "pass_far" => self.pass_far = n.clamp(0., 1e3) as f32,
            "wander" => self.wander = n.clamp(0., 0.9),
            "hold" => self.hold = n.clamp(1., 1e6),
            "swing" => self.swing = n.clamp(1., 1e6),
            "turn" => self.turn = n.clamp(0., 1e3) as f32,
            "turn_at" => self.turn_at = n.clamp(0.001, 1e3) as f32,
            "through" => self.through = n.clamp(0., 12.) as f32,
            "enter" => self.enter = n.clamp(0.2, 0.8) as f32,
            "gas" => self.gas = n.clamp(0., 20.) as f32,
            "relief" => self.relief = n.clamp(0., 100.) as f32,
            "companions" => self.companions = n.clamp(0., 10.) as f32,
            "novae" => self.novae = n.clamp(0., 600.),
            "detail" => self.detail = n.round().clamp(0., 2.) as usize,
            "crowd" => self.crowd = n.clamp(0., 8.) as f32,
            "stars" => self.stars = n.clamp(0., 256.) as usize,
            _ => return Err(bad()),
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SceneKind {
    Flight,
    Stars,
    Pass,
    Field(FieldOptions),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adaptive {
    Off,
    Rate,
    Crowd,
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub mode: Mode,
    pub format: Format,
    pub palette: PaletteKind,
    pub scene: SceneKind,
    pub fps: u32,
    pub battery: bool,
    pub duration: Option<Duration>,
    pub adaptive: Adaptive,
    pub place_delay: Duration,
    pub scale: f64,
    pub speed: f64,
    pub seed: u64,
    pub mbps: f64,
    pub trust: bool,
    /// Paint the field on the GPU once a device is ready.
    pub gpu: bool,
    pub stats: bool,
    pub trace: bool,
    pub overlay: bool,
    pub mark_poses: bool,
    pub stored_blocks: bool,
}

impl Config {
    pub fn can_share(self) -> bool {
        kitty_graphics::shared::AVAILABLE
            && self.mode == Mode::Filtered
            && !self.trust
            && self.mbps == 0.
    }

    pub fn parse<'a>(args: impl Iterator<Item = &'a str>) -> Result<Self, String> {
        // Choose scene defaults first so explicit overrides work on either
        // side of scene=field. As elsewhere the last occurrence wins.
        let args: Vec<_> = args.collect();
        let full = args.iter().rev().find_map(|s| s.strip_prefix("scene=")) == Some("field");
        let mut field = FieldOptions::default();
        let mut palette = None;
        let mut c = Self {
            mode: if full { Mode::Filtered } else { Mode::Dense },
            format: if full { Format::Auto } else { Format::Zlib },
            palette: PaletteKind::Standard,
            scene: SceneKind::Flight,
            fps: 60,
            battery: false,
            duration: None,
            adaptive: Adaptive::Off,
            place_delay: Duration::ZERO,
            scale: if full { 0.375 } else { 0.5 },
            speed: 1.,
            seed: if full { 0 } else { 3 },
            mbps: 0.,
            trust: false,
            gpu: false,
            stats: false,
            trace: false,
            overlay: false,
            mark_poses: false,
            stored_blocks: false,
        };
        for arg in args {
            if arg == "--stats" {
                c.stats = true;
                continue;
            }
            if arg == "--trace" {
                c.trace = true;
                continue;
            }
            if arg == "--overlay" {
                c.overlay = true;
                continue;
            }
            if arg == "--mark-poses" {
                c.mark_poses = true;
                continue;
            }
            if arg == "--stored-blocks" {
                c.stored_blocks = true;
                continue;
            }
            let invalid = || format!("invalid option {arg:?} (see --help)");
            let (key, value) = arg.split_once('=').ok_or_else(invalid)?;
            let number = |lo: f64, hi: f64| {
                value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| (lo..=hi).contains(v))
                    .ok_or_else(invalid)
            };
            match (key, value) {
                ("mode", "retained") => c.mode = Mode::Retained,
                ("mode", "dense") => c.mode = Mode::Dense,
                ("mode", "filtered") => c.mode = Mode::Filtered,
                ("mode", "hybrid") => c.mode = Mode::Hybrid,
                ("format", "zlib") => c.format = Format::Zlib,
                ("format", "png") => c.format = Format::Png,
                ("format", "png8") => c.format = Format::Png8,
                ("format", "shm") => c.format = Format::Shm,
                ("format", "shm-zlib") => c.format = Format::ShmZlib,
                ("format", "shm-png8") => c.format = Format::ShmPng8,
                ("format", "auto") => c.format = Format::Auto,
                ("palette", "standard") => palette = Some(PaletteKind::Standard),
                ("palette", "compact") => palette = Some(PaletteKind::Compact),
                ("palette", "gradient") => palette = Some(PaletteKind::Gradient),
                ("palette", _) => {
                    return Err("palette must be standard, compact or gradient".into());
                }
                ("scene", "stars") => c.scene = SceneKind::Stars,
                ("scene", "flight") => c.scene = SceneKind::Flight,
                ("scene", "pass") => c.scene = SceneKind::Pass,
                ("scene", "field") => c.scene = SceneKind::Field(field),
                ("trust", "0" | "1") => c.trust = value == "1",
                ("gpu", "0" | "1") => c.gpu = value == "1",
                ("battery", "0" | "1") => c.battery = value == "1",
                ("adaptive", "0") => c.adaptive = Adaptive::Off,
                ("adaptive", "1") => c.adaptive = Adaptive::Rate,
                ("adaptive", "crowd") => c.adaptive = Adaptive::Crowd,
                ("place_ms", _) => {
                    c.place_delay = Duration::from_millis(value.parse().map_err(|_| invalid())?);
                }
                ("fps", _) => {
                    c.fps = value
                        .parse()
                        .ok()
                        .filter(|n| (1..=60).contains(n))
                        .ok_or_else(invalid)?
                }
                ("scale", _) => c.scale = number(if full { 0.125 } else { 0.25 }, 1.)?,
                ("seconds", _) => {
                    let seconds = value.parse().map_err(|_| invalid())?;
                    let limit = Duration::try_from_secs_f64(seconds).map_err(|_| invalid())?;
                    if limit.is_zero() {
                        return Err(invalid());
                    }
                    c.duration = Some(limit);
                }
                ("speed", _) => c.speed = number(0.05, 4.)?,
                ("seed", _) => c.seed = value.parse().map_err(|_| invalid())?,
                ("mbps", _) => {
                    let rate = number(0., 1e6)?;
                    c.mbps = if rate == 0. { 0. } else { rate.max(1.) };
                }
                _ if full => field.set(key, value)?,
                _ => return Err(invalid()),
            }
        }
        if full {
            field.speed = c.speed;
            field.pass_far = field.pass_far.max(field.pass_near);
            c.scene = SceneKind::Field(field);
            if c.seed == 0 {
                let nanos = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                c.seed = ((nanos as u64) ^ (u64::from(std::process::id()) << 32)).max(1);
            }
        }
        if c.gpu && !full {
            return Err("gpu=1 requires scene=field".into());
        }
        if c.gpu && !cfg!(feature = "gpu") {
            return Err("gpu=1 requires a build with --features gpu".into());
        }
        if c.adaptive == Adaptive::Crowd && !full {
            return Err("adaptive=crowd requires scene=field".into());
        }
        if (full || c.scene == SceneKind::Pass || c.adaptive != Adaptive::Off)
            && c.mode != Mode::Filtered
        {
            return Err("scene=field, scene=pass and adaptation each require mode=filtered".into());
        }
        if c.format == Format::Png8 && c.mode != Mode::Filtered {
            return Err("format=png8 requires mode=filtered".into());
        }
        if let Some(palette) = palette {
            if c.format != Format::Png8 {
                return Err("palette requires format=png8".into());
            }
            c.palette = palette;
        }
        if !c.place_delay.is_zero() {
            if c.format != Format::Png8 || c.adaptive != Adaptive::Off || c.mbps > 0. {
                return Err("place_ms requires format=png8, adaptive=0 and mbps=0".into());
            }
            if c.place_delay.as_millis() > u128::from(500 / c.fps) {
                return Err("place_ms must fit in half a frame period".into());
            }
        }
        if c.format.is_shared() && !c.can_share() {
            return Err(format!(
                "format={} requires macOS or Linux, mode=filtered, trust=0 and mbps=0",
                c.format.name()
            ));
        }
        if c.trace && c.stats {
            return Err("choose either --trace or --stats".into());
        }
        if c.stored_blocks && (!c.trace || c.format != Format::ShmZlib) {
            return Err("--stored-blocks requires --trace and format=shm-zlib".into());
        }
        if c.overlay && (c.mode != Mode::Filtered || c.mbps != 0.) {
            return Err("--overlay requires mode=filtered and mbps=0".into());
        }
        if c.mark_poses && (!c.trace || c.mode != Mode::Filtered || c.mbps != 0.) {
            return Err("--mark-poses requires --trace, mode=filtered and mbps=0".into());
        }
        if c.trace && !cfg!(any(target_os = "macos", target_os = "linux")) {
            return Err("--trace requires a macOS or Linux thread CPU clock".into());
        }
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduled_placement_needs_a_fixed_png8_clock() {
        let parse =
            |arg| Config::parse(["scene=field", "format=png8", "place_ms=8", arg].into_iter());
        assert_eq!(
            parse("fps=60").unwrap().place_delay,
            Duration::from_millis(8)
        );
        for arg in [
            "place_ms=9",
            "place_ms=2.5",
            "place_ms=-1",
            "adaptive=1",
            "adaptive=crowd",
            "mbps=1",
            "format=auto",
            "format=shm-png8",
        ] {
            assert!(parse(arg).is_err(), "{arg}");
        }
        let slow =
            Config::parse(["place_ms=16", "format=png8", "scene=field", "fps=30"].into_iter())
                .unwrap();
        assert_eq!(slow.place_delay, Duration::from_millis(16));
        assert!(
            Config::parse(["scene=field", "place_ms=0"].into_iter())
                .unwrap()
                .place_delay
                .is_zero()
        );
    }

    #[test]
    fn gpu_painting_is_opt_in_and_field_only() {
        let parse = |args: &[&str]| Config::parse(args.iter().copied());
        assert!(!parse(&["scene=field"]).unwrap().gpu);
        assert!(!parse(&["scene=field", "gpu=1", "gpu=0"]).unwrap().gpu);
        assert_eq!(parse(&["gpu=1"]).unwrap_err(), "gpu=1 requires scene=field");
        assert!(parse(&["scene=field", "gpu=2"]).is_err());
        let on = parse(&["gpu=1", "scene=field"]);
        if cfg!(feature = "gpu") {
            assert!(on.unwrap().gpu);
        } else {
            assert_eq!(
                on.unwrap_err(),
                "gpu=1 requires a build with --features gpu"
            );
        }
    }

    #[test]
    fn default_flight_and_overrides() {
        let c = Config::parse(std::iter::empty()).unwrap();
        assert_eq!((c.mode, c.scale, c.fps, c.seed), (Mode::Dense, 0.5, 60, 3));
        assert_eq!(c.scene, SceneKind::Flight);
        assert!(!c.trust && !c.stats && !c.trace && c.adaptive == Adaptive::Off);
        assert_eq!(c.format, Format::Zlib);
        assert_eq!(c.mbps, 0.);
        assert_eq!(c.duration, None);
        let c = Config::parse(["mode=retained", "mbps=0.5", "scene=stars"].into_iter()).unwrap();
        assert_eq!(
            (c.mode, c.mbps, c.scene),
            (Mode::Retained, 1., SceneKind::Stars)
        );
        assert!(Config::parse(["scene=pass", "mode=filtered"].into_iter()).is_ok());
    }

    #[test]
    fn battery_is_opt_in_and_keeps_the_configured_fps() {
        let parse = |args: &[&str]| Config::parse(args.iter().copied());
        assert!(!parse(&[]).unwrap().battery);
        let c = parse(&["battery=1", "fps=47"]).unwrap();
        assert!(c.battery);
        assert_eq!(c.fps, 47);
        assert!(!parse(&["battery=1", "battery=0"]).unwrap().battery);
        assert!(parse(&["battery=2"]).is_err());
    }

    #[test]
    fn adaptive_crowd_is_field_only_and_obeys_the_last_setting() {
        let parse = |last| Config::parse(["adaptive=crowd", "scene=field", last].into_iter());
        assert_eq!(parse("mbps=16").unwrap().adaptive, Adaptive::Crowd);
        assert_eq!(parse("adaptive=1").unwrap().adaptive, Adaptive::Rate);
        assert_eq!(parse("adaptive=0").unwrap().adaptive, Adaptive::Off);
        assert!(parse("scene=pass").is_err());
        assert!(Config::parse(["mode=filtered", "adaptive=crowd"].into_iter()).is_err());
    }

    #[test]
    fn field_is_filtered_and_explicit_overrides_are_order_independent() {
        let field = Config::parse(["scene=field"].into_iter()).unwrap();
        assert_eq!(field.scene, SceneKind::Field(FieldOptions::default()));
        assert_eq!(
            (field.mode, field.format, field.scale, field.fps),
            (Mode::Filtered, Format::Auto, 0.375, 60)
        );
        assert_ne!(field.seed, 0);
        let settings = [
            "seed=3",
            "format=png",
            "pass_far=0.2",
            "speed=0.05",
            "only=ring,pair",
            "scale=0.5",
            "scene=field",
            "detail=3",
            "group=-1",
            "through=0",
            "pass_near=0.55",
        ];
        let a = Config::parse(settings.into_iter()).unwrap();
        let b = Config::parse(settings.into_iter().rev()).unwrap();
        for c in [a, b] {
            assert_eq!((c.seed, c.format, c.scale), (3, Format::Png, 0.5));
            let SceneKind::Field(opts) = c.scene else {
                panic!()
            };
            assert_eq!(
                (
                    opts.pass_near,
                    opts.pass_far,
                    opts.detail,
                    opts.group,
                    opts.through
                ),
                (0.55, 0.55, 2, 1, 0.)
            );
            assert_eq!(opts.only, Selection::parse("pair ring").unwrap());
            assert_eq!(opts.speed, 0.05);
        }
        for arg in [
            "through=inf",
            "detail=NaN",
            "only=bogus",
            "mode=retained",
            "group=",
            "encoder=test",
            "turns=2",
        ] {
            assert!(
                Config::parse(["scene=field", arg].into_iter()).is_err(),
                "{arg}"
            );
        }
        assert!(Config::parse(["only=grand", "scene=pass", "mode=filtered"].into_iter()).is_err());
    }

    #[test]
    fn timed_runs_accept_positive_durations_independent_of_camera_speed() {
        let c = Config::parse(["seconds=24.3", "speed=4"].into_iter()).unwrap();
        assert_eq!(c.duration, Some(Duration::from_millis(24_300)));
        for v in ["0", "-1", "1e-12", "inf", "NaN", "1e40", "1min"] {
            assert!(Config::parse([format!("seconds={v}").as_str()].into_iter()).is_err());
        }
    }

    #[test]
    fn automatic_transfer_is_opt_in_and_respects_limits() {
        let filtered = Config::parse(["mode=filtered"].into_iter()).unwrap();
        assert_eq!(filtered.format, Format::Zlib);
        let auto =
            Config::parse(["format=auto", "mode=filtered", "scene=pass"].into_iter()).unwrap();
        assert_eq!(auto.format, Format::Auto);
        assert_eq!(auto.can_share(), kitty_graphics::shared::AVAILABLE);
        for arg in [
            "trust=1",
            "mbps=1",
            "mode=dense",
            "mode=retained",
            "mode=hybrid",
        ] {
            let c = Config::parse(["mode=filtered", "format=auto", arg].into_iter()).unwrap();
            assert!(!c.can_share(), "{arg}");
        }
    }

    #[test]
    fn smaller_field_frames_keep_the_requested_cadence() {
        for scale in ["scale=0.125", "scale=0.1875"] {
            let c = Config::parse([scale, "scene=field", "fps=30"].into_iter()).unwrap();
            assert_eq!((c.mode, c.fps, c.speed), (Mode::Filtered, 30, 1.));
            assert!(c.scale < 0.25);
            assert!(Config::parse(["scene=field", "scene=pass", scale].into_iter()).is_err());
        }
        assert!(Config::parse(["scene=field", "scale=0.1249"].into_iter()).is_err());
    }

    #[test]
    fn indexed_png_needs_an_opaque_composite_and_an_explicit_request() {
        let c = Config::parse(["scene=field", "format=png8", "mbps=24"].into_iter()).unwrap();
        assert_eq!(c.format, Format::Png8);
        assert_eq!(c.format.name(), "png8");
        for mode in ["mode=dense", "mode=retained", "mode=hybrid"] {
            assert!(Config::parse([mode, "format=png8"].into_iter()).is_err());
        }
    }

    #[test]
    fn palette_choices_only_change_explicit_inline_png8() {
        let parse = |args: &[&str]| Config::parse(args.iter().copied());
        let field = ["scene=field", "format=png8"];
        assert_eq!(parse(&field).unwrap().palette, PaletteKind::Standard);
        let compact = parse(&["palette=compact", "scene=field", "format=png8"]).unwrap();
        assert_eq!(compact.palette, PaletteKind::Compact);
        let gradient = parse(&["scene=field", "format=png8", "palette=gradient"]).unwrap();
        assert_eq!(gradient.palette, PaletteKind::Gradient);
        assert_eq!(compact.scale, 0.375);
        assert_eq!(compact.fps, 60);
        assert_eq!(
            parse(&[
                "scene=field",
                "format=png8",
                "palette=compact",
                "palette=standard"
            ])
            .unwrap()
            .palette,
            PaletteKind::Standard
        );
        for arg in [
            "format=auto",
            "format=png",
            "format=shm-png8",
            "format=zlib",
        ] {
            assert!(parse(&["scene=field", "palette=compact", arg]).is_err());
            assert!(parse(&["scene=field", "palette=gradient", arg]).is_err());
        }
        assert!(parse(&["scene=field", "format=png8", "palette=invalid"]).is_err());
    }

    #[test]
    fn overlay_uses_the_camera_grid_with_or_without_tracing() {
        let parse = |args: &[&str]| Config::parse(args.iter().copied());
        assert!(!parse(&["scene=field"]).unwrap().overlay);
        assert!(parse(&["--overlay"]).is_err());
        assert!(parse(&["scene=field", "--overlay", "mbps=15"]).is_err());
        let c = parse(&["--overlay", "scene=field", "--stats"]).unwrap();
        assert!(c.overlay && c.stats && !c.trace && !c.mark_poses);
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            let c = parse(&["scene=field", "--overlay", "--trace", "--mark-poses"]).unwrap();
            assert!(c.overlay && c.mark_poses);
        }
    }

    #[test]
    fn pose_marks_require_a_traced_camera_grid() {
        assert!(
            !Config::parse(["scene=field"].into_iter())
                .unwrap()
                .mark_poses
        );
        for args in [
            vec!["--mark-poses", "scene=field"],
            vec!["--mark-poses", "--trace"],
            vec!["--mark-poses", "--trace", "scene=field", "mbps=12"],
        ] {
            assert!(Config::parse(args.into_iter()).is_err());
        }
        if cfg!(any(target_os = "macos", target_os = "linux")) {
            let c = Config::parse(["scene=field", "--trace", "--mark-poses"].into_iter()).unwrap();
            assert!(c.mark_poses);
        }
    }

    #[test]
    fn stored_blocks_require_an_explicit_compressed_shared_trace() {
        for other in ["auto", "shm", "zlib", "png", "png8", "shm-png8"] {
            let args = [
                "scene=field",
                "--trace",
                "--stored-blocks",
                &format!("format={other}"),
            ];
            assert!(Config::parse(args.into_iter()).is_err());
        }
        let args = ["scene=field", "format=shm-zlib", "--stored-blocks"];
        assert!(Config::parse(args.into_iter()).is_err());
        if kitty_graphics::shared::AVAILABLE {
            let trace = ["scene=field", "format=shm-zlib", "--trace"];
            let normal = Config::parse(trace.into_iter()).unwrap();
            assert!(!normal.stored_blocks);
            let stored =
                Config::parse(args.into_iter().chain(["--trace", "--mark-poses"])).unwrap();
            assert!(stored.stored_blocks && stored.mark_poses);
        }
    }

    #[test]
    fn rejects_unusable_settings() {
        for format in ["format=shm", "format=shm-zlib", "format=shm-png8"] {
            for arg in ["trust=1", "mbps=10", "mode=dense", "mode=hybrid"] {
                assert!(Config::parse([format, "mode=filtered", arg].into_iter()).is_err());
            }
            assert_eq!(
                Config::parse([format, "mode=filtered"].into_iter()).is_ok(),
                kitty_graphics::shared::AVAILABLE
            );
        }
        assert!(Config::parse(["--stats", "--trace"].into_iter()).is_err());
        for arg in [
            "mode=bad",
            "format=jpeg",
            "scene=near",
            "scene=pass",
            "adaptive=1",
            "adaptive=2",
            "fps=0",
            "fps=61",
            "speed=inf",
            "speed=0",
            "scale=NaN",
            "scale=-1",
            "mbps=-1",
            "seed=-1",
            "trust=true",
            "--helpful",
        ] {
            assert!(Config::parse([arg].into_iter()).is_err(), "{arg}");
        }
    }
}
