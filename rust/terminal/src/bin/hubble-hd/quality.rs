//! Fixed camera times keep rendering differences separate from PTY and display timing.
use crate::{
    camera::{Size, deep_period, grid, samples},
    config::SceneKind,
    raster::Raster,
    scene::Scene,
};

pub(crate) const PANE: Size = [2916, 1705];

fn size(scale: f64) -> Size {
    samples(grid(PANE, 1.), scale)
}

/// Compare rasters at the same normalized pixel centers. This models
/// bilinear enlargement, without assuming a particular terminal uses it.
pub(crate) fn pane_sample(view: &Raster<3>, [w, h]: Size, x: u32, y: u32) -> [u8; 3] {
    let [cols, rows] = view.size;
    view.sample(
        (x as f32 + 0.5) * cols as f32 / w as f32 - 0.5,
        (y as f32 + 0.5) * rows as f32 / h as f32 - 0.5,
    )
}

#[test]
#[ignore = "manual release-mode comparison at full pane resolution"]
fn compare_filtered_scales() {
    let [w, h] = PANE;
    let mut scene = Scene::new(3, SceneKind::Pass);
    println!("seconds,rms_channel,abs_gt_8_pct,mean_green_375,mean_green_333");
    for at in [1., 3.6, 11.5, 15., 17., 19., 23.95] {
        let frames = [0.375, 0.333].map(|scale| scene.filtered(size(scale), at, 0.));
        let mut squares = 0_u64;
        let mut over = 0_u64;
        let mut green = [0_u64; 2];
        for y in 0..h {
            for x in 0..w {
                let [lhs, rhs] = frames.each_ref().map(|view| pane_sample(view, PANE, x, y));
                green[0] += u64::from(lhs[1]);
                green[1] += u64::from(rhs[1]);
                for (l, r) in lhs.into_iter().zip(rhs) {
                    let diff = u64::from(l.abs_diff(r));
                    squares += diff * diff;
                    over += u64::from(diff > 8);
                }
            }
        }
        let n = f64::from(w * h);
        let rms = (squares as f64 / (3. * n)).sqrt();
        let percent = 100. * over as f64 / (3. * n);
        let [left, right] = green.map(|sum| sum as f64 / n);
        println!("{at},{rms:.3},{percent:.3},{left:.3},{right:.3}");
    }
}

fn change(a: &Raster<3>, b: &Raster<3>) -> f64 {
    assert_eq!(a.size, b.size);
    let differences = a.pixels.as_flattened().iter().zip(b.pixels.as_flattened());
    let n = differences.len();
    let sum: u64 = differences
        .map(|(l, r)| u64::from(l.abs_diff(*r)).pow(2))
        .sum();
    (sum as f64 / n as f64).sqrt()
}

#[test]
fn filtered_sky_is_continuous_at_sheet_and_star_boundaries() {
    use crate::camera::DEEP_SECONDS;
    let mut sky = Scene::new(3, SceneKind::Stars);
    for at in [
        deep_period(),
        3. * deep_period(),
        DEEP_SECONDS,
        2. * DEEP_SECONDS,
    ] {
        let mut frame = |dt| sky.filtered([308, 180], at + dt, 0.);
        let ordinary = change(&frame(-0.5 / 60.), &frame(0.5 / 60.));
        let instant = change(&frame(-1e-7), &frame(1e-7));
        // Allow for rounding of the projected positions and 8-bit light.
        assert!(ordinary > 0., "stationary sky at {at}");
        assert!(instant < 0.1, "jump at {at}: {instant} levels RMS");
    }
}

/// At 60 Hz compare one ordinary step on either side of each sky refresh
/// against the step that spans it. The nearly simultaneous pair isolates
/// a change of sampling grid from actual travel.
#[test]
#[ignore = "manual comparison of the first six sky refreshes"]
fn compare_sky_steps() {
    println!("scale,refresh,before,across,after,instant");
    for scale in [0.375, 0.333] {
        let mut sky = Scene::new(3, SceneKind::Stars);
        for i in 1..=6 {
            let at = f64::from(i) * deep_period();
            let mut frame = |dt| sky.filtered(size(scale), at + dt, 0.);
            let [a, b, c, d] = [-1.5, -0.5, 0.5, 1.5].map(|ticks| frame(ticks / 60.));
            let instant = change(&frame(-1e-7), &frame(1e-7));
            println!(
                "{scale},{i},{:.4},{:.4},{:.4},{instant:.4}",
                change(&a, &b),
                change(&b, &c),
                change(&c, &d)
            );
        }
    }
}
