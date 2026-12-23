//! One deterministic flight. Time is in simulation seconds, including after a missed frame.

pub type Size = [u32; 2];

/// Keep the Lua deep and near layer budgets, including the even crop dimensions.
pub fn grid([w, h]: Size, share: f64) -> Size {
    let limit = (2_400_000.0 * share / (w as f64 * h as f64))
        .sqrt()
        .min(1.0);
    [w, h].map(|n| ((n as f64 * limit * 0.5) as u32).max(1) * 2)
}

pub fn samples(grid: Size, scale: f64) -> Size {
    grid.map(|n| (n as f64 * scale).round().max(2.0) as u32)
}

// Field.new(2560, 1440), LuaJIT seed 3. Its first leg is straight for 32.68 s.
// Hold that heading throughout the study, independent of the scene's random seed.
const HEADING: [f64; 2] = [0.02602069809686625, 0.06634800631857429];
pub const FOCUS: [f64; 2] = [(1.0 + HEADING[0]) / 2.0, (1.0 + HEADING[1]) / 2.0];
pub const DEEP_SECONDS: f64 = 26.0;
pub const NEAR_SECONDS: f64 = 6.0;

/// A 10% increase in the width of the background triggers the next painting.
pub fn deep_period() -> f64 {
    DEEP_SECONDS * 1.1_f64.log2()
}

/// Fraction of the original image visible after the given time.
pub fn span(age: f64, doubling: f64) -> f64 {
    (-age / doubling).exp2()
}

/// Zoom around the same point as Field:window in hubble-hd.lua. Round the
/// extent to an even size before rounding the offset so the center stays put.
pub fn crop([width, height]: Size, fraction: f64) -> [u32; 4] {
    let axis = |n: u32, heading: f64| {
        let span = 2 * ((0.5 * fraction * n as f64).round() as u32).clamp(1, n / 2);
        let margin = n - span;
        let offset = ((margin as f64 + heading * (1.0 - fraction) * n as f64) / 2.0).round();
        ((offset as u32).min(margin), span)
    };
    let (x, w) = axis(width, HEADING[0]);
    let (y, h) = axis(height, HEADING[1]);
    [x, y, w, h]
}

#[cfg(test)]
mod tests {
    use super::*;

    // A crop can change every tick and still move stars in uneven steps.
    // Compare displacement against a continuous zoom at 25 fixed points.
    fn step_error(size: Size, step: f64, windows: &[[u32; 4]]) -> f64 {
        let points = [0.15, 0.30, 0.50, 0.70, 0.85];
        let mut sum = 0.;
        for (i, pair) in windows.windows(2).enumerate() {
            let zoom = |tick: usize| 1. / span(tick as f64 * step, DEEP_SECONDS);
            let growth = zoom(i + 1) - zoom(i);
            for (axis, pixels) in [2560., 1440.].into_iter().enumerate() {
                // Each axis contributes the same error for all five locations
                // on the other axis. Average the two squared components together.
                for p in points {
                    let project = |window: [u32; 4]| {
                        (p * size[axis] as f64 - window[axis] as f64) / window[axis + 2] as f64
                    };
                    let movement = project(pair[1]) - project(pair[0]);
                    let ideal = (p - FOCUS[axis]) * growth;
                    sum += ((movement - ideal) * pixels).powi(2);
                }
            }
        }
        (sum / ((windows.len() - 1) * points.len()) as f64).sqrt()
    }

    #[test]
    fn replay_lua_deep_layer() {
        let size = grid([2560, 1440], 1.0);
        assert_eq!(size, [2064, 1160]);
        assert_eq!(samples(size, 0.5), [1032, 580]);
        for (speed, multiplier, ticks, holds, rms_pixels) in [
            (1.0, 1, 214, 88, 0.499),
            (1.0, 2, 214, 13, 0.259),
            (0.25, 1, 858, 712, 0.292),
            (0.25, 2, 858, 579, 0.199),
        ] {
            let size = size.map(|v| v * multiplier);
            let step = speed / 60.0;
            assert_eq!((deep_period() / step) as usize, ticks);
            let windows: Vec<_> = (0..=ticks)
                .map(|i| crop(size, span(i as f64 * step, DEEP_SECONDS)))
                .collect();
            assert_eq!(windows.windows(2).filter(|p| p[0] == p[1]).count(), holds);
            assert!((step_error(size, step, &windows) - rms_pixels).abs() < 0.0005);
        }
    }

    #[test]
    fn tiny_and_wide_panes_stay_in_bounds() {
        for pane in [[1, 1], [1, 8192], [8192, 1], [853, 479], [7680, 4320]] {
            let [w, h] = grid(pane, 0.85);
            for t in [0.0, 0.01, 3.0, 60.0, 1e6] {
                let [x, y, cw, ch] = crop([w, h], span(t, NEAR_SECONDS));
                assert!(cw >= 2 && ch >= 2 && x + cw <= w && y + ch <= h);
            }
        }
    }
}
