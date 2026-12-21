//! A second saver for a terminal known to support Kitty graphics. Upload a
//! landscape once, then pan and zoom with a single placement per frame.
use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event::{self, DisableMouseCapture, EnableMouseCapture, Event, MouseEventKind},
    execute, queue,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use rex_saver::Encoder;
use std::{
    io::{self, IsTerminal, Write},
    time::{Duration, Instant},
};

const WIDTH: u32 = 1536;
const HEIGHT: u32 = 864;

fn landscape() -> Vec<u8> {
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 3) as usize);
    let mut seed = 42u32;
    for row in 0..HEIGHT {
        for col in 0..WIDTH {
            let x = (col as f32 - 0.60 * WIDTH as f32) / HEIGHT as f32;
            let y = row as f32 / HEIGHT as f32;
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let noise = seed as f32 / u32::MAX as f32;
            let distance = x.hypot(y - 0.45);
            let glow = (-distance * 5.0).exp();
            let star = if noise > 0.998 && y < 0.44 {
                140.0 * (1.0 - 2.0 * y)
            } else {
                0.0
            };
            let mut rgb = [
                8.0 + 380.0 * y * y + 170.0 * glow + star,
                11.0 + 145.0 * y * y + 88.0 * glow + star,
                38.0 + 140.0 * y + 23.0 * glow + star,
            ];
            if distance < 0.063 {
                rgb = [255.0, 234.0, 181.0];
            }
            for i in 0..4 {
                let k = i as f32;
                let a = x * (8.0 + k) + k * 4.0;
                let ridge = 0.51
                    + k * 0.041
                    + 0.039 * a.sin()
                    + 0.012 * (4.3 * a).sin()
                    + 0.003 * (18.0 * a).sin();
                if y > ridge {
                    rgb = [98.0 - 28.0 * k, 57.0 - 13.0 * k, 96.0 - 18.0 * k];
                }
            }
            if y > 0.65 {
                let depth = (y - 0.65) / 0.35;
                let wave = (y * 400.0 + (x * 46.0 + y * 120.0).sin() + 0.8 * noise).sin();
                let glint = (-x.abs() * 9.0).exp() * (1.0 - depth) * (0.7 + 0.5 * wave);
                rgb = [
                    8.0 + 210.0 * glint,
                    20.0 + 97.0 * glint,
                    57.0 + 52.0 * glint - depth * 27.0,
                ];
            }
            pixels.extend(rgb.map(|c| (c + noise * 2.0) as u8));
        }
    }
    pixels
}

fn run(out: &mut impl Write) -> io::Result<()> {
    let mut size = terminal::size()?;
    let image = Encoder::default().upload(out, 1, WIDTH, HEIGHT, &landscape())?;
    let start = Instant::now();
    let period = Duration::from_secs_f64(1.0 / 24.0);
    let mut next = start;
    loop {
        let now = Instant::now();
        if now >= next {
            let phase = start.elapsed().as_secs_f64() * 0.16;
            let zoom = 0.76 + 0.08 * phase.cos();
            let w = (WIDTH as f64 * zoom) as u32;
            let h = (HEIGHT as f64 * zoom) as u32;
            let x = ((WIDTH - w) as f64 * (0.5 + 0.46 * phase.sin())) as u32;
            queue!(out, MoveTo(0, 0))?;
            image.place(out, 1, [x, (HEIGHT - h) / 2, w, h], [size.0, size.1], 1)?;
            out.flush()?;
            next = (next + period).max(Instant::now());
        }
        if event::poll(next.saturating_duration_since(Instant::now()))? {
            match event::read()? {
                Event::Resize(w, h) => size = (w, h),
                Event::Key(_)
                | Event::Mouse(event::MouseEvent {
                    kind: MouseEventKind::Down(_),
                    ..
                }) if start.elapsed() > Duration::from_millis(500) => break,
                _ => {}
            }
        }
    }
    image.delete(out)
}

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    if !out.is_terminal() || !io::stdin().is_terminal() {
        return Err(io::Error::other(
            "Dusk needs an interactive Kitty graphics terminal",
        ));
    }
    terminal::enable_raw_mode()?;
    let result =
        execute!(out, EnterAlternateScreen, Hide, EnableMouseCapture).and_then(|_| run(&mut out));
    let leave = execute!(out, DisableMouseCapture, Show, LeaveAlternateScreen);
    let restore = terminal::disable_raw_mode();
    result.and(leave).and(restore)
}
