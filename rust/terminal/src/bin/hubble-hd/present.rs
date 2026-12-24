#[cfg(unix)]
use crate::closing::Closing;
use crate::{
    camera::{DEEP_SECONDS, NEAR_SECONDS, Size, crop, span},
    config::{Adaptive, Config, Format, Mode, SceneKind},
    paint::{Layer, Painter, Request, Upload},
    scene::sky_time,
    trace::{Stats, Summary, Trace, thread_cpu},
};
use kitty_graphics::{Image, shared::Lease};
use saver_terminal::{Adjustment, Cadence, Clock, Screen};
use std::{
    io::{self, Write},
    sync::mpsc::{self, RecvTimeoutError, TryRecvError},
    thread,
    time::{Duration, Instant},
};

/// A terminal can answer the probe and still never take an image. Give up on
/// the first one quickly. After that a late release means a busy terminal, so
/// wait much longer, then send a fresh image in place of the lost one.
const FIRST_RELEASE: Duration = Duration::from_millis(750);
const LATER_RELEASE: Duration = Duration::from_secs(10);

struct Visible {
    request: Request,
    size: Size,
    image: Image,
    last: Option<([u32; 4], [u16; 2])>,
}

impl Visible {
    fn place(&mut self, at: f64, cells: [u16; 2], batch: &mut Vec<u8>) -> io::Result<()> {
        let age = at - self.request.at;
        let rect = match self.request.layer {
            Layer::Composite | Layer::Overlay => [0, 0, self.size[0], self.size[1]],
            Layer::Sky => crop(self.size, span(age, DEEP_SECONDS)),
            Layer::Spiral => crop(self.size, span(age, NEAR_SECONDS)),
        };
        if self.last != Some((rect, cells)) {
            let z = self.request.layer.slot() as i32 + 1;
            self.image.place(batch, 1, rect, cells, z)?;
            self.last = Some((rect, cells));
        }
        Ok(())
    }
}

#[derive(Default)]
struct Display {
    visible: [Option<Visible>; 2],
    next_upload: Duration,
    next_adaptive_frame: Duration,
    batch: Vec<u8>,
}

impl Display {
    // A resize resets the adaptive schedule, even when the event arrived
    // before this tick. Keep the charge for bytes already written.
    fn deadline(&self, resized: bool) -> Duration {
        if resized {
            self.next_upload
        } else {
            self.next_upload.max(self.next_adaptive_frame)
        }
    }

    fn stale(&self, request: &Request, viewport: Size) -> bool {
        request.viewport != viewport
            || match &self.visible[request.layer.slot()] {
                Some(old) => old.request.id == request.id,
                // A queued composite depends on its predecessor having
                // reached the screen, even when its dimensions still fit.
                None => request.layer == Layer::Composite && !request.initial,
            }
    }

    fn request(&self, c: Config, at: f64, viewport: Size) -> Option<Request> {
        let current = |i: usize| {
            self.visible[i]
                .as_ref()
                .filter(|v| v.request.viewport == viewport)
        };
        let (layer, when) = if c.mode == Mode::Filtered {
            (Layer::Composite, at)
        } else {
            let base = sky_time(at);
            let sky = current(0).map_or(f64::NEG_INFINITY, |v| v.request.at);
            let spiral = current(1).map_or(f64::NEG_INFINITY, |v| v.request.at);
            // Keep the cheaper placement clock independent of rotation updates.
            // When paced, avoid starving either overdue layer.
            // Hybrid samples the foreground at its fractional pose. Let
            // the retained sky keep its independent placement clock.
            let (front, hz) = if c.mode == Mode::Hybrid {
                (Layer::Overlay, 20.)
            } else {
                (Layer::Spiral, 10.)
            };
            let turn_due = c.scene != SceneKind::Stars && (spiral * hz).floor() < (at * hz).floor();
            if sky < base && (!turn_due || sky <= spiral) {
                (Layer::Sky, base)
            } else if turn_due {
                (front, at)
            } else {
                return None;
            }
        };
        // Alternate two IDs per layer. Never overwrite the visible image.
        let slot = layer.slot();
        let first = 2 + 2 * slot as u32;
        let id = first
            + u32::from(
                self.visible[slot]
                    .as_ref()
                    .is_some_and(|v| v.request.id == first),
            );
        Some(Request {
            layer,
            at: when,
            viewport,
            id,
            initial: self.visible[0].is_none(),
            crowd_fade: 0.,
        })
    }

    fn present(
        &mut self,
        out: &mut impl Write,
        replacement: Option<Upload>,
        at: f64,
        cells: [u16; 2],
        spare: &mut Vec<u8>,
    ) -> io::Result<bool> {
        let old = replacement.and_then(|upload| {
            let slot = upload.request.layer.slot();
            *spare = upload.bytes;
            self.visible[slot].replace(Visible {
                request: upload.request,
                size: upload.size,
                image: upload.image,
                last: None,
            })
        });
        // Keep large unplaced uploads outside the synchronized update. Only
        // expose the new image once the entire transfer has finished.
        let batch = &mut self.batch;
        batch.clear();
        for layer in self.visible.iter_mut().flatten() {
            layer.place(at, cells, batch)?;
        }
        if let Some(old) = old {
            old.image.delete(batch)?
        }
        if batch.is_empty() {
            return Ok(false);
        }
        out.write_all(b"\x1b[?2026h\x1b[H")?;
        out.write_all(batch)?;
        out.write_all(b"\x1b[?2026l")?;
        out.flush()?;
        Ok(true)
    }
}

enum Delivery {
    Show(Upload),
    More(Upload),
    Resized,
    Wake,
}

impl Delivery {
    fn cancel(out: &mut impl Write, item: Upload, wake: bool) -> io::Result<Self> {
        item.image.delete(out)?;
        out.flush()?;
        Ok(if wake { Self::Wake } else { Self::Resized })
    }

    // The previous image stays visible. Wait outside the synchronized
    // update and outside write timing, with the next paint already running.
    fn place_at(
        self,
        deadline: Duration,
        clock: &mut Clock,
        out: &mut impl Write,
        stats: &mut Stats,
    ) -> io::Result<Self> {
        let Self::Show(item) = self else {
            return Ok(self);
        };
        let start = clock.current().0;
        if start < deadline {
            let screen = clock.wait_until(deadline)?;
            stats.place_wait += clock.current().0 - start;
            if screen.is_none_or(|s| s.pixels != item.request.viewport) {
                return Self::cancel(out, item, screen.is_none());
            }
        }
        Ok(Self::Show(item))
    }
}

/// The worker paints one frame ahead. Pose zero may take several ticks to
/// prepare. Anchor the motion when we can actually show it, so the second
/// pose advances by one period regardless of the startup cost.
fn next_pose(first: Option<Duration>, slot: Duration, period: Duration, ready: bool) -> Duration {
    match first {
        Some(start) => slot - start + period,
        None if ready => period,
        None => Duration::ZERO,
    }
}

// A late wake during a budget wait can exhaust the current slot.
// Let the clock skip expired slots before admitting another upload.
fn upload_target(
    slot: Duration,
    period: Duration,
    wake: Duration,
    due: Duration,
) -> Option<Duration> {
    (wake < slot + period).then_some(slot.max(due))
}

// Charge from actual admission, but measure the frame ceiling from
// the target so small wake delays don't accumulate on a fast link.
fn next_composite(
    target: Duration,
    period: Duration,
    wake: Duration,
    charge: Duration,
) -> Duration {
    (target + period).max(wake + charge)
}

/// Allow one frame interval for painting. At half rate this is two input
/// ticks. The next input tick is still the earliest possible upload.
/// A slow write advances the camera to at least the time it finished.
fn paced_pose(
    first: Option<Duration>,
    next_tick: Duration,
    lead: Duration,
    now: Duration,
    upload: Duration,
) -> Option<Duration> {
    if upload >= next_tick + lead && upload > now + lead {
        return None;
    }
    let target = upload.max(next_tick).max(now);
    Some(first.map_or(Duration::ZERO, |start| target - start))
}

fn feedback(
    rate: &mut Cadence,
    stats: &mut Stats,
    elapsed: Duration,
    work: Option<Duration>,
    charge: Duration,
) {
    match rate.observe_budgeted(elapsed, work, charge) {
        Adjustment::None => {}
        Adjustment::Rate => stats.rate_changes += 1,
        Adjustment::Work => stats.crowd_changes += 1,
    }
}

/// A complete filtered frame is the only source of motion. If the painter
/// narrowly missed this tick, wait on the channel instead of losing a whole
/// period. Preserve input responsiveness and leave the next tick alone.
fn take_frame<T>(
    ready: &mpsc::Receiver<T>,
    grace: Duration,
    stats: &mut Stats,
) -> io::Result<Option<T>> {
    let failed = || io::Error::other("painter stopped");
    match ready.try_recv() {
        Ok(item) => Ok(Some(item)),
        Err(TryRecvError::Disconnected) => Err(failed()),
        Err(TryRecvError::Empty) if grace.is_zero() => Ok(None),
        Err(TryRecvError::Empty) => {
            stats.paint_waits += 1;
            match ready.recv_timeout(grace) {
                Ok(item) => {
                    stats.paint_arrivals += 1;
                    Ok(Some(item))
                }
                Err(RecvTimeoutError::Timeout) => Ok(None),
                Err(RecvTimeoutError::Disconnected) => Err(failed()),
            }
        }
    }
}

/// Stop at complete Kitty APC boundaries. A delete cancels a partial transfer.
/// There is no interrupting a single blocked OS write.
fn send(
    out: &mut impl Write,
    mut item: Upload,
    clock: &mut Clock,
    stats: &mut Stats,
) -> io::Result<Delivery> {
    let end = item.ends.pop_front().expect("a transfer is pending");
    let mut rest = &item.bytes[item.sent..end];
    while !rest.is_empty() {
        let n = if rest.len() <= 32768 {
            rest.len()
        } else {
            rest[..32768]
                .windows(2)
                .rposition(|w| w == b"\x1b\\")
                .ok_or_else(|| io::Error::other("unterminated Kitty chunk"))?
                + 2
        };
        out.write_all(&rest[..n])?;
        rest = &rest[n..];
        stats.bytes += n as u64;
        if rest.is_empty() {
            out.flush()?;
            if item.sent == 0 {
                stats.uploads += 1
            } else {
                stats.edits += 1
            }
        }
        let wake = clock.waking()?;
        if wake || clock.current().1.pixels != item.request.viewport {
            return Delivery::cancel(out, item, wake);
        }
    }
    item.sent = end;
    if item.ends.is_empty() {
        Ok(Delivery::Show(item))
    } else {
        Ok(Delivery::More(item))
    }
}

// Finish all queries before starting the clock or giving the painter a format.
// A stalled reader after a successful probe still goes through normal cleanup.
fn select_format(config: Config, out: &mut impl Write) -> io::Result<Format> {
    match config.format {
        Format::Auto if config.trust || config.mode != Mode::Filtered => Ok(Format::Zlib),
        Format::Auto if config.can_share() && saver_terminal::shared_supported(out)? => {
            Ok(Format::Shm)
        }
        Format::Auto if saver_terminal::png_supported(out)? => Ok(Format::Png),
        Format::Auto => Ok(Format::Zlib),
        Format::Png if !config.trust && !saver_terminal::png_supported(out)? => {
            Err(io::Error::other("no Kitty PNG reply (try format=zlib)"))
        }
        Format::Png8 if !config.trust && !saver_terminal::indexed_png_supported(out)? => Err(
            io::Error::other("no Kitty PNG reply for indexed color (try format=png)"),
        ),
        Format::Shm if !saver_terminal::shared_supported(out)? => Err(io::Error::other(
            "no Kitty shared memory confirmation (try format=png or format=zlib)",
        )),
        Format::ShmZlib if !saver_terminal::shared_zlib_supported(out)? => Err(io::Error::other(
            "no Kitty shared memory confirmation for zlib (try format=auto)",
        )),
        Format::ShmPng8 if !saver_terminal::shared_indexed_png_supported(out)? => {
            Err(io::Error::other(
                "no Kitty shared memory confirmation for indexed PNG (try format=png8)",
            ))
        }
        format => Ok(format),
    }
}

pub fn run(
    mut config: Config,
    out: &mut impl Write,
    trace: &mut Trace,
    mut summary: Option<&mut Summary>,
    #[cfg(unix)] closing: Closing,
) -> io::Result<(Stats, Format)> {
    config.format = select_format(config, out)?;
    let band_limit = if config.mbps > 0.
        && config.mode != Mode::Filtered
        && !config.trust
        && saver_terminal::frame_edits(out)?
    {
        Some(((config.mbps * 1e6 / 8. / f64::from(config.fps)) as usize).max(32768))
    } else {
        None
    };
    let (jobs, requests) = mpsc::sync_channel::<(Request, Vec<u8>)>(1);
    let (done, ready) = mpsc::sync_channel(1);
    let worker = thread::Builder::new()
        .name("hubble-paint".to_owned())
        .spawn(move || {
            let mut painter = Painter::new(config, band_limit);
            while let Ok((job, buf)) = requests.recv() {
                if done.send(painter.prepare(job, buf)).is_err() {
                    break;
                }
            }
        })?;
    let mut stats = Stats::default();
    let mut display = Display::default();
    let mut spare = Vec::new();
    let mut power = crate::power::Power::new(config.battery, config.fps);
    power.poll();
    stats.effective_fps = power.fps;
    let mut clock = Clock::new(power.fps)?;
    let mut pause = crate::pause::Pause::from_env();
    let mut held = Duration::ZERO;
    let on_grid = config.mode == Mode::Filtered && config.mbps == 0.;
    let paced = config.mode == Mode::Filtered && config.mbps > 0.;
    let mut first_pose = None;
    let mut cadence = match config.adaptive {
        Adaptive::Off => None,
        Adaptive::Crowd if matches!(config.scene, SceneKind::Field(opt) if opt.crowd > 0.) => {
            Some(Cadence::new(clock.period()).with_lighter_frames(Duration::from_secs(1)))
        }
        Adaptive::Rate | Adaptive::Crowd => Some(Cadence::new(clock.period())),
    };
    let mut viewport = clock.current().1.pixels;
    if let Some(timing) = &mut summary {
        timing.initial_pixels = viewport;
    }
    let mut busy = false;
    let mut pending: Option<Upload> = None;
    let mut waiting: Option<(Lease, Duration)> = None;
    let mut reader_took_one = false;
    let mut missed_releases = 0;
    let mut failure = None;
    let failed = || io::Error::other("painter stopped");
    let submit = |request, spare: &mut Vec<u8>| {
        jobs.send((request, std::mem::take(spare)))
            .map_err(|_| failed())
    };
    // One worker job at most. While a replacement arrives in bands, hold
    // just that replacement and keep projecting the two visible layers.
    'flight: loop {
        // Hold the last placement. At most one outstanding paint can finish.
        // Keep seconds= a wall-time limit even while the camera is stopped.
        while stats.batches > 0 && pause.requested() {
            #[cfg(unix)]
            if closing.requested() {
                break 'flight;
            }
            let mut wait = crate::pause::CHECK;
            if let Some(limit) = config.duration {
                let remaining = limit.saturating_sub(clock.current().0 + held);
                if remaining.is_zero() {
                    stats.limit_reached = true;
                    break 'flight;
                }
                wait = wait.min(remaining);
            }
            let began = Instant::now();
            if clock.hold(wait)? {
                break 'flight;
            }
            held += began.elapsed();
        }
        // Read the source before sleeping, outside the presentation deadline.
        // The queued image already targets this tick. Only retime its successor.
        let changed = config.battery && power.poll();
        let Some((elapsed, screen)) = clock.tick_with_resize(|screen, left| {
            // A fixed-rate composite is already being painted for this
            // deadline. Repaint that same pose at the new size while we still
            // have time. Consume the old result before submitting another job.
            // Late changes still go through the usual stale-frame check.
            if on_grid
                && config.adaptive == Adaptive::Off
                && busy
                && first_pose.is_some()
                && missed_releases == 0
                && viewport != screen.pixels
            {
                let grace = (left / 2).min(Duration::from_millis(5));
                if let Some(result) = take_frame(&ready, grace, &mut stats)? {
                    let mut frame = result?;
                    viewport = screen.pixels;
                    frame.request.viewport = viewport;
                    submit(frame.request, &mut frame.bytes)?;
                }
            }
            Ok(())
        })?
        else {
            break;
        };
        #[cfg(unix)]
        if closing.requested() {
            break;
        }
        let slot = clock.scheduled();
        let incoming_fps = stats.effective_fps;
        if changed {
            clock.set_fps(power.fps)?;
            stats.effective_fps = power.fps;
            stats.battery_changes += 1;
            if let Some(rate) = &mut cadence {
                rate.set_period(clock.period());
                display.next_adaptive_frame = Duration::ZERO;
            }
        }
        let period = clock.period();
        // If the budget opens inside this tick, wake at the deadline
        // instead of spending another whole period on the previous image.
        // A resize interrupts the wait and goes through the stale check.
        let due = display.deadline(viewport != screen.pixels);
        let (elapsed, screen) = if paced
            && (busy || pending.is_some())
            && elapsed < due
            && due < slot + period
            && config.duration.is_none_or(|limit| due + held < limit)
        {
            if clock.wait_until(due)?.is_none() {
                break;
            }
            clock.current()
        } else {
            (elapsed, screen)
        };
        // Check before waiting for shared data or skipping an adaptive tick.
        // Follow the normal wake path to release images and restore the TTY.
        if config.duration.is_some_and(|limit| elapsed + held >= limit) {
            stats.limit_reached = true;
            break;
        }
        let Some(target) = upload_target(slot, period, elapsed, due) else {
            continue;
        };
        stats.ticks += 1;
        if let Some(timing) = &mut summary {
            timing.tick(clock.deadlines() - stats.ticks, incoming_fps);
        }
        if config.trace {
            stats.trace_tick(elapsed, slot, clock.deadlines() - stats.ticks);
        }
        // The timer is normally checked at each tick. If this last tick
        // cannot place its image before the limit, don't start an upload.
        if config
            .duration
            .is_some_and(|limit| slot + config.place_delay >= limit)
        {
            if config.trace {
                trace.record(elapsed, screen, stats, clock.resizes());
            }
            continue;
        }
        if viewport != screen.pixels {
            viewport = screen.pixels;
            if let Some(rate) = &mut cadence {
                rate.reset_samples();
                display.next_adaptive_frame = Duration::ZERO;
            }
        }
        // At most one published object. Poll once per tick so wake and resize
        // remain live even if the reader stops taking shared images.
        if let Some((lease, deadline)) = &mut waiting {
            match lease.released() {
                Ok(true) => {
                    waiting = None;
                    reader_took_one = true;
                }
                Ok(false) if elapsed < *deadline => {
                    missed_releases += 1;
                    stats.shm_waits += 1;
                    if let Some(timing) = &mut summary {
                        timing.shm_waits = stats.shm_waits;
                    }
                    if let Some(rate) = &mut cadence {
                        feedback(rate, &mut stats, elapsed, None, Duration::ZERO);
                    }
                    if config.trace {
                        trace.record(elapsed, screen, stats, clock.resizes());
                    }
                    continue;
                }
                // Dropping the lease removes the name. The misses above mark
                // the queued pose as stale, so the next image is a current one.
                Ok(false) if reader_took_one => waiting = None,
                result => {
                    failure = Some(result.err().unwrap_or_else(|| {
                        io::Error::new(
                            io::ErrorKind::TimedOut,
                            "terminal did not release shared image",
                        )
                    }));
                    break;
                }
            }
        }
        // Keep input and shared memory cleanup on the fast clock. The camera
        // still uses elapsed time even on the first frame after a rate change.
        if paced {
            // The combined deadline already limits presentation. An intervening
            // tick can still start the paint needed when the budget opens.
            stats.skipped_ticks += u64::from(display.next_adaptive_frame >= slot + period);
        } else if let Some(rate) = &mut cadence
            && !rate.due(elapsed)
        {
            stats.skipped_ticks += 1;
            if config.trace {
                trace.record(elapsed, screen, stats, clock.resizes());
            }
            continue;
        }
        if busy {
            let grace = if config.format.is_shared() && stats.batches > 0 {
                clock.until_next_tick().min(Duration::from_millis(5))
            } else {
                Duration::ZERO
            };
            if let Some(result) = take_frame(&ready, grace, &mut stats)? {
                busy = false;
                pending = Some(result?);
            } else if config.mode == Mode::Filtered && stats.batches > 0 && elapsed >= target {
                stats.worker_misses += 1;
                if config.trace {
                    // After the empty check, including any existing channel wait.
                    stats.worker_miss_at = clock.current().0;
                }
                if let Some(rate) = &mut cadence {
                    feedback(rate, &mut stats, elapsed, None, Duration::ZERO);
                }
            }
        }
        if let Some(stale) = pending.take_if(|v| {
            // A reader just over one tick late can use the queued pose.
            // After a longer delay repaint from elapsed time.
            missed_releases > 1 || display.stale(&v.request, screen.pixels)
        }) {
            missed_releases = 0;
            if stale.sent > 0 {
                stale.image.delete(out)?;
                out.flush()?
            }
            spare = stale.bytes;
        }
        let mut following = on_grid.then(|| {
            next_pose(first_pose, slot, clock.period(), pending.is_some()).as_secs_f64()
                * config.speed
        });
        let mut upload = None;
        let mut transfer = Duration::ZERO;
        if elapsed >= target
            && let Some(mut item) = pending.take()
        {
            if item.sent == 0 {
                stats.paint += item.paint;
                stats.encode += item.encode;
                stats.paint_cpu += item.paint_cpu;
                stats.encode_cpu += item.encode_cpu;
                stats.gpu = item.gpu;
            }
            // A filtered frame has no retained state to update. Let the
            // painter start the opposite ID while we write this frame.
            if let Some(at) = following {
                let id = item.request.id ^ 1; // The other half of this pair.
                submit(
                    Request {
                        id,
                        at,
                        initial: false,
                        crowd_fade: cadence.as_ref().map_or(0., |rate| rate.reduction(elapsed)),
                        ..item.request
                    },
                    &mut spare,
                )?;
                busy = true;
            }
            let before = stats.bytes;
            let cpu = thread_cpu(config.trace);
            let start = Instant::now();
            if let Some(frame) = item.shared.take() {
                missed_releases = 0;
                let size = frame.pixel_bytes();
                match frame.publish() {
                    Ok(lease) => {
                        stats.shared_bytes += size as u64;
                        let limit = if reader_took_one {
                            LATER_RELEASE
                        } else {
                            FIRST_RELEASE
                        };
                        waiting = Some((lease, clock.current().0 + limit));
                    }
                    Err(error) => {
                        failure = Some(error);
                        break;
                    }
                }
            }
            let mut delivery = send(out, item, &mut clock, &mut stats)?;
            transfer = start.elapsed();
            stats.write_cpu += thread_cpu(config.trace).saturating_sub(cpu);
            stats.write += transfer;
            stats.max_write = stats.max_write.max(transfer);
            if !config.place_delay.is_zero() {
                // A slow transfer uses up the time reserved for delivery.
                // Keep the same tick schedule, even on the final tick.
                let deadline = slot + config.place_delay;
                delivery = delivery.place_at(deadline, &mut clock, out, &mut stats)?;
            }
            let mut charge = Duration::ZERO;
            if config.mbps > 0. {
                charge = Duration::from_secs_f64(
                    8. * (stats.bytes - before) as f64 / (config.mbps * 1e6),
                );
                display.next_upload = if paced {
                    next_composite(target, period, elapsed, charge)
                } else {
                    elapsed + charge
                };
            }
            match delivery {
                Delivery::Show(item) => {
                    if item.request.layer == Layer::Composite && stats.batches > 0 {
                        let worker = item.paint + item.encode;
                        stats.worker_over += u64::from(worker >= period);
                        stats.write_over += u64::from(transfer >= period);
                        stats.budget_over += u64::from(charge > period);
                        if let Some(rate) = &mut cadence {
                            feedback(
                                rate,
                                &mut stats,
                                clock.current().0,
                                Some(worker.max(transfer)),
                                charge,
                            );
                            if paced {
                                display.next_adaptive_frame = target + rate.interval();
                            }
                        }
                    }
                    upload = Some(item);
                }
                Delivery::More(item) => pending = Some(item),
                Delivery::Wake => {
                    if config.trace {
                        let (elapsed, screen) = clock.current();
                        trace.record(elapsed, screen, stats, clock.resizes());
                    }
                    break;
                }
                Delivery::Resized => {
                    // A resize during the hold has already consumed the
                    // event. The successor was painted for the old size
                    // with the ID that's still visible. Refill below if
                    // it's ready, otherwise the next tick checks staleness.
                    if !config.place_delay.is_zero()
                        && let Some(next) = take_frame(&ready, Duration::ZERO, &mut stats)?
                    {
                        spare = next?.bytes;
                        busy = false;
                        viewport = clock.current().1.pixels;
                        if first_pose.is_none() {
                            following = Some(0.);
                        }
                    }
                }
            }
        }
        // Recheck after a slow write. Paint during the last tick of a pacing
        // delay, but enforce the actual deadline before sending the result.
        let (elapsed, Screen { cells, pixels }) = clock.current();
        let at = elapsed.as_secs_f64() * config.speed;
        // Only completed replacements change the sampled pose. A crop
        // placement can move either layer without adding any new pixels.
        if let Some(item) = &upload {
            match item.request.layer {
                Layer::Sky => stats.skies += 1,
                Layer::Spiral | Layer::Overlay => stats.spirals += 1,
                Layer::Composite => {
                    first_pose.get_or_insert(target);
                    stats.skies += 1;
                    stats.spirals += u64::from(config.scene != SceneKind::Stars);
                    stats.pose_us = (item.request.at * 1e6).round() as u64;
                    stats.png8_crc32 = item.png8_crc32;
                    if config.trace {
                        stats.encoded_at = clock.elapsed_at(item.encoded_at);
                    }
                    stats.placed_fade(item.request.crowd_fade);
                }
            }
        }
        let replacement = upload.is_some();
        if display.present(out, upload, at, cells, &mut spare)? {
            stats.batches += 1;
            if let Some(timing) = &mut summary {
                timing.sent(stats.ticks, clock.resizes(), replacement, transfer);
            }
        }
        if config.trace {
            let (elapsed, screen) = clock.current();
            trace.record(elapsed, screen, stats, clock.resizes());
        }
        // Startup or a discarded resize job can leave the one-frame
        // pipeline empty. Use the same timeline when filling it again.
        if busy || pending.is_some() {
            continue;
        }
        let when = if paced {
            let Some(pose) = paced_pose(
                first_pose,
                slot + period,
                cadence.as_ref().map_or(period, Cadence::interval),
                clock.current().0,
                display.deadline(viewport != pixels),
            ) else {
                continue;
            };
            pose.as_secs_f64() * config.speed
        } else {
            if elapsed + period < display.next_upload {
                continue;
            }
            following.unwrap_or(at)
        };
        if let Some(mut request) = display.request(config, when, pixels) {
            request.crowd_fade = cadence.as_ref().map_or(0., |rate| rate.reduction(elapsed));
            submit(request, &mut spare)?;
            busy = true;
        }
    }
    stats.resizes = clock.resizes();
    if config.trace {
        trace.finish(&stats);
    }
    drop(waiting);
    if let Some(item) = pending
        && item.sent > 0
    {
        item.image.delete(out)?
    }
    drop(jobs);
    for layer in display.visible.into_iter().flatten() {
        layer.image.delete(out)?
    }
    out.flush()?;
    worker.join().map_err(|_| failed())?;
    failure.map_or(Ok((stats, config.format)), Err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resizing_back_cannot_present_a_speculative_second_frame_first() {
        let config = Config::parse(["mode=filtered"].into_iter()).unwrap();
        let display = Display::default();
        let original = [640, 360];
        let first = display.request(config, 0., original).unwrap();
        let queued = Request {
            id: first.id ^ 1,
            initial: false,
            at: 1. / 60.,
            ..first
        };
        // A resize canceled the first upload and the original size came
        // back before the queued worker result was polled.
        assert!(display.stale(&first, [800, 450]));
        assert!(display.stale(&queued, original));
        assert!(!display.stale(&first, original));
    }

    #[test]
    fn first_pose_waits_for_preparation_then_motion_keeps_time() {
        let period = Duration::from_secs_f64(1. / 60.);
        let first = period * 6;
        assert_eq!(next_pose(None, first, period, false), Duration::ZERO);
        assert_eq!(next_pose(None, first, period, true), period);
        assert_eq!(
            next_pose(Some(first), first + period, period, true),
            2 * period
        );
        // A stall or resize must not restart the timeline.
        assert_eq!(
            next_pose(Some(first), first + period * 5, period, false),
            6 * period
        );
    }

    #[test]
    fn budget_opens_inside_a_tick_without_a_burst_when_images_shrink() {
        let ms = Duration::from_millis;
        let period = ms(40);
        let first = Some(ms(80));
        assert_eq!(paced_pose(None, ms(40), period, ms(0), ms(0)), Some(ms(0)));
        // 45 ms worth of data, sent 1 ms after the 80 ms tick.
        let target = upload_target(ms(80), period, ms(81), ms(0)).unwrap();
        let due = next_composite(target, period, ms(81), ms(45));
        assert_eq!(due, ms(126));
        assert_eq!(
            paced_pose(first, ms(120), period, ms(88), due),
            Some(ms(46))
        );
        // The next image is much smaller. Retain the shifted frame
        // ceiling, without accumulating 2 ms of wake jitter per update.
        let target = upload_target(ms(120), period, ms(128), due).unwrap();
        let due = next_composite(target, period, ms(128), ms(10));
        assert_eq!(due, ms(166));
        assert_eq!(
            paced_pose(first, ms(160), period, ms(134), due),
            Some(ms(86))
        );
    }

    #[test]
    fn half_rate_keeps_the_paint_tick_for_a_capped_frame() {
        let ms = Duration::from_millis;
        let period = ms(40);
        // The last target was 87 ms into the flight. Half rate allows the
        // next one at 167. The byte budget can open on either side of that.
        for (charge, expected) in [(15, 167), (79, 167), (87, 175), (133, 221)] {
            let display = Display {
                next_upload: next_composite(ms(87), period, ms(88), ms(charge)),
                next_adaptive_frame: ms(87) + 2 * period,
                ..Display::default()
            };
            let due = display.deadline(false);
            assert_eq!(due, ms(expected));
            let slot = ms(expected / 40 * 40);
            let paint = slot - 2 * period;
            assert_eq!(
                paced_pose(
                    Some(ms(87)),
                    paint + period,
                    2 * period,
                    paint.max(ms(88)),
                    due
                ),
                Some(due - ms(87))
            );
            assert_eq!(upload_target(slot, period, due, due), Some(due));
        }
    }

    #[test]
    fn a_slow_painter_can_use_both_ticks_at_half_rate() {
        let ms = Duration::from_millis;
        let tick = ms(40);
        let work = ms(50);
        let mut rate = Cadence::new(tick);
        for at in [0, 250, 500, 600, 850, 1100] {
            rate.observe(ms(at), Some(work));
        }
        let start = ms(1120);
        let now = start + ms(2);
        let next = start + tick;
        let due = start + rate.interval();
        assert_eq!(rate.interval(), 2 * tick);
        assert!(now + work < due && next + work > due);
        assert_eq!(
            paced_pose(Some(start), next, rate.interval(), now, due),
            Some(ms(80))
        );
        // With another tick of byte charges, wait one tick to start the
        // worker. The target remains the actual upload deadline.
        let later = due + tick;
        assert_eq!(
            paced_pose(Some(start), next, rate.interval(), now, later),
            None
        );
        assert_eq!(
            paced_pose(Some(start), next + tick, rate.interval(), next, later),
            Some(ms(120))
        );
    }

    #[test]
    fn resizing_drops_the_old_frame_deadline_but_keeps_the_upload_charge() {
        let ms = Duration::from_millis;
        let mut display = Display {
            next_upload: ms(157),
            next_adaptive_frame: ms(197),
            ..Display::default()
        };
        assert_eq!(display.deadline(false), ms(197));
        assert_eq!(display.deadline(true), ms(157));
        display.next_upload = ms(210);
        assert_eq!(display.deadline(true), ms(210));
    }

    #[test]
    fn oversleep_skips_expired_slots_before_charging_a_small_image() {
        let ms = Duration::from_millis;
        let period = ms(40);
        let due = ms(126);
        assert_eq!(upload_target(ms(120), period, ms(160), due), None);
        assert_eq!(upload_target(ms(120), period, ms(245), due), None);
        let target = upload_target(ms(240), period, ms(245), due).unwrap();
        assert_eq!(next_composite(target, period, ms(245), ms(5)), ms(280));
        assert_eq!(next_composite(target, period, ms(245), ms(48)), ms(293));
    }

    #[test]
    fn a_cancelled_first_upload_can_delay_the_origin_inside_a_tick() {
        let ms = Duration::from_millis;
        let period = ms(40);
        // A partial transfer before the resize still cost bytes.
        let first = upload_target(ms(80), period, ms(111), ms(110)).unwrap();
        assert_eq!(first, ms(110));
        let due = next_composite(first, period, ms(111), ms(5));
        assert_eq!(
            paced_pose(Some(first), ms(120), period, ms(114), due),
            Some(period)
        );
    }

    #[test]
    fn defer_the_paint_until_needed_and_catch_up_after_a_slow_write() {
        let ms = Duration::from_millis;
        let period = ms(40);
        let first = Some(ms(40));
        let due = ms(160);
        // 160 belongs to the next period after [120, 160).
        assert_eq!(paced_pose(first, ms(120), period, ms(89), due), None);
        assert_eq!(
            paced_pose(first, ms(160), period, ms(122), due),
            Some(ms(120))
        );
        assert_eq!(
            paced_pose(first, ms(120), period, ms(211), due),
            Some(ms(171))
        );
        // A resize during an outstanding upload keeps the first pose at zero.
        assert_eq!(paced_pose(None, ms(160), period, ms(122), due), Some(ms(0)));
    }

    #[test]
    fn late_paint_timeout_keeps_the_job_and_reports_disconnection() {
        let (tx, rx) = mpsc::sync_channel(1);
        let mut stats = Stats::default();
        assert_eq!(take_frame(&rx, Duration::ZERO, &mut stats).unwrap(), None);
        assert_eq!(stats.paint_waits, 0);
        let grace = Duration::from_millis(1);
        assert_eq!(take_frame(&rx, grace, &mut stats).unwrap(), None);
        tx.send(12).unwrap();
        assert_eq!(take_frame(&rx, grace, &mut stats).unwrap(), Some(12));
        assert_eq!((stats.paint_waits, stats.paint_arrivals), (1, 0));
        drop(tx);
        assert!(take_frame(&rx, grace, &mut stats).is_err());
    }

    #[test]
    fn hybrid_reuses_the_sky_and_keeps_the_overlay_uncropped() {
        let c = Config::parse(["mode=hybrid", "format=png"].into_iter()).unwrap();
        let mut painter = Painter::new(c, None);
        let mut display = Display::default();
        let mut out = Vec::new();
        let mut spare = Vec::new();
        let viewport = [640, 360];
        for (layer, size) in [(Layer::Sky, [1280, 720]), (Layer::Overlay, [320, 180])] {
            let request = display.request(c, 0., viewport).unwrap();
            assert!(request.layer == layer);
            let image = painter
                .prepare(request, std::mem::take(&mut spare))
                .unwrap();
            assert_eq!(image.size, size);
            display
                .present(&mut out, Some(image), 0., [80, 24], &mut spare)
                .unwrap();
        }
        assert!(display.request(c, 0.049, viewport).is_none());
        out.clear();
        display
            .present(&mut out, None, 0.049, [80, 24], &mut spare)
            .unwrap();
        let placements = std::str::from_utf8(&out).unwrap();
        assert!(placements.contains("a=p,i=2,"));
        assert!(!placements.contains("a=p,i=4,"));
        assert_eq!(
            display.request(c, 0.05, viewport).unwrap().layer,
            Layer::Overlay
        );
    }

    #[test]
    fn replacement_ids_and_unchanged_crops() {
        let c = Config::parse(["mode=dense", "scene=stars"].into_iter()).unwrap();
        let mut display = Display::default();
        let viewport = [640, 360];
        let cells = [80, 24];
        let mut buf = Vec::new();
        let mut out = Vec::new();
        let mut painter = Painter::new(c, Some(4096));
        let first = display.request(c, 0., viewport).unwrap();
        let initial = painter.prepare(first, Vec::new()).unwrap();
        assert_eq!(initial.size, [1280, 720]);
        assert_eq!(initial.ends.len(), 1);
        assert!(
            display
                .present(&mut out, Some(initial), 0., cells, &mut buf)
                .unwrap()
        );
        out.clear();
        assert!(
            !display
                .present(&mut out, None, 0., cells, &mut buf)
                .unwrap()
        );
        assert!(out.is_empty());
        assert!(display.request(c, 1., viewport).is_none());
        // Reposition with a different cell count even when pixels are unchanged.
        assert!(
            display
                .present(&mut out, None, 0., [40, 12], &mut buf)
                .unwrap()
        );
        let next = display.request(c, 4., viewport).unwrap();
        assert_ne!(next.id, first.id);
        let replacement = painter.prepare(next, buf).unwrap();
        assert!(replacement.ends.len() > 1);
        assert_eq!(replacement.ends.back(), Some(&replacement.bytes.len()));
        let mut start = 0;
        for &end in &replacement.ends {
            assert!(replacement.bytes[start..end].ends_with(b"\x1b\\"));
            if start > 0 {
                assert!(replacement.bytes[start..end].starts_with(b"\x1b_Ga=f,"));
                assert!(end - start <= 4096);
            }
            start = end;
        }
        assert_ne!(display.request(c, 1., [320, 180]).unwrap().id, first.id);
    }
}
