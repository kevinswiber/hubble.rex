pub const HELP: &str = "hubble-hd [key=value ...] [--stats | --trace]

Rust flights for a Kitty graphics terminal. Press a key or click to exit.
  mode=dense|retained|filtered|hybrid
    dense (default) or retained  Move a crop over a double or regular sky grid
    filtered                    Sample the whole view at fractional positions
    hybrid                      Dense sky, up to 20 spiral poses per simulation second
  format=zlib|png|shm           Default zlib, row edits always zlib
    shm                         Local raw pixels (filtered, macOS/Linux, trust=0, mbps=0)
  scene=flight|stars|pass       One spiral, stars only or a fly-through (filtered)
  fps=60                        Target ticks per second (1..60)
  adaptive=0                    1 permits half-rate updates under load (filtered)
  scale=0.5                     Painting resolution (0.25..1)
  speed=1                       Camera speed (0.05..4)
  seed=3                        Unsigned scene seed
  mbps=0                        Pace image data in megabits/s (0 off, minimum 1)
  trust=0                       1 skips the probe (required outside Unix)
  --stats                       Print producer timings on exit
  --trace                       First 3600 ticks as CSV on exit (2>flight.csv, macOS/Linux)";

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
    Shm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneKind {
    Flight,
    Stars,
    Pass,
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub mode: Mode,
    pub format: Format,
    pub scene: SceneKind,
    pub fps: u32,
    pub adaptive: bool,
    pub scale: f64,
    pub speed: f64,
    pub seed: u64,
    pub mbps: f64,
    pub trust: bool,
    pub stats: bool,
    pub trace: bool,
}

impl Config {
    pub fn parse<'a>(args: impl Iterator<Item = &'a str>) -> Result<Self, String> {
        let mut c = Self {
            mode: Mode::Dense,
            format: Format::Zlib,
            scene: SceneKind::Flight,
            fps: 60,
            adaptive: false,
            scale: 0.5,
            speed: 1.,
            seed: 3,
            mbps: 0.,
            trust: false,
            stats: false,
            trace: false,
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
                ("format", "shm") => c.format = Format::Shm,
                ("scene", "stars") => c.scene = SceneKind::Stars,
                ("scene", "flight") => c.scene = SceneKind::Flight,
                ("scene", "pass") => c.scene = SceneKind::Pass,
                ("trust", "0" | "1") => c.trust = value == "1",
                ("adaptive", "0" | "1") => c.adaptive = value == "1",
                ("fps", _) => {
                    c.fps = value
                        .parse()
                        .ok()
                        .filter(|n| (1..=60).contains(n))
                        .ok_or_else(invalid)?
                }
                ("scale", _) => c.scale = number(0.25, 1.)?,
                ("speed", _) => c.speed = number(0.05, 4.)?,
                ("seed", _) => c.seed = value.parse().map_err(|_| invalid())?,
                ("mbps", _) => {
                    let rate = number(0., 1e6)?;
                    c.mbps = if rate == 0. { 0. } else { rate.max(1.) };
                }
                _ => return Err(invalid()),
            }
        }
        if (c.scene == SceneKind::Pass || c.adaptive) && c.mode != Mode::Filtered {
            return Err("scene=pass and adaptive=1 each require mode=filtered".into());
        }
        if c.format == Format::Shm
            && (!kitty_graphics::shared::AVAILABLE
                || c.mode != Mode::Filtered
                || c.trust
                || c.mbps > 0.)
        {
            return Err(
                "format=shm requires macOS or Linux, mode=filtered, trust=0 and mbps=0".into(),
            );
        }
        if c.trace && c.stats {
            return Err("choose either --trace or --stats".into());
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
    fn default_flight_and_overrides() {
        let c = Config::parse(std::iter::empty()).unwrap();
        assert_eq!((c.mode, c.scale, c.fps, c.seed), (Mode::Dense, 0.5, 60, 3));
        assert_eq!(c.scene, SceneKind::Flight);
        assert!(!c.trust && !c.stats && !c.trace && !c.adaptive);
        assert_eq!(c.format, Format::Zlib);
        assert_eq!(c.mbps, 0.);
        let c = Config::parse(["mode=retained", "mbps=0.5", "scene=stars"].into_iter()).unwrap();
        assert_eq!(
            (c.mode, c.mbps, c.scene),
            (Mode::Retained, 1., SceneKind::Stars)
        );
        assert!(Config::parse(["scene=pass", "mode=filtered"].into_iter()).is_ok());
    }

    #[test]
    fn rejects_unusable_settings() {
        for arg in ["trust=1", "mbps=10", "mode=dense", "mode=hybrid"] {
            assert!(Config::parse(["format=shm", "mode=filtered", arg].into_iter()).is_err());
        }
        assert_eq!(
            Config::parse(["format=shm", "mode=filtered"].into_iter()).is_ok(),
            kitty_graphics::shared::AVAILABLE
        );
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
