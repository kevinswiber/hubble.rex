//! Optional C ABI used by hubble-hd.lua. One job moves back and forth. The
//! worker owns the pixels while encoding and never touches Lua or the terminal.
//! All calls with the same handle must be serialized by its owner.

use super::Encoder;
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[derive(Default)]
struct Job {
    id: u32,
    width: u32,
    height: u32,
    row: Option<u32>,
    pixels: Vec<u8>,
    output: Vec<u8>,
}

struct Worker {
    submit: SyncSender<Job>,
    results: Receiver<Job>,
    thread: JoinHandle<()>,
    slot: Option<Job>,
}

#[unsafe(no_mangle)]
extern "C" fn rex_saver_new_v1() -> *mut Worker {
    let (submit, requests) = sync_channel::<Job>(1);
    let (reply, results) = sync_channel(1);
    let Ok(thread) = thread::Builder::new().spawn(move || {
        let mut encoder = Encoder::default();
        for mut job in requests {
            job.output.clear();
            if encoder
                .encode(
                    &mut job.output,
                    job.id,
                    job.width,
                    job.height,
                    &job.pixels,
                    job.row.map(|y| [0, y]),
                )
                .is_err()
                || reply.send(job).is_err()
            {
                break;
            }
        }
    }) else {
        return std::ptr::null_mut();
    };
    Box::into_raw(Box::new(Worker {
        submit,
        results,
        thread,
        slot: Some(Job::default()),
    }))
}

// SAFETY: worker is a live, exclusive handle from new. pixels is readable for
// len bytes for this call only. No pointer into the Lua heap escapes.
#[unsafe(no_mangle)]
unsafe extern "C" fn rex_saver_start_v1(
    worker: *mut Worker,
    id: u32,
    width: u32,
    height: u32,
    pixels: *const u8,
    len: usize,
) -> bool {
    unsafe { start(worker, id, width, height, pixels, len, None) }
}

// SAFETY: same as start. The caller checks that the rows fit in the image.
#[unsafe(no_mangle)]
unsafe extern "C" fn rex_saver_edit_v1(
    worker: *mut Worker,
    id: u32,
    width: u32,
    height: u32,
    pixels: *const u8,
    len: usize,
    row: u32,
) -> bool {
    unsafe { start(worker, id, width, height, pixels, len, Some(row)) }
}

unsafe fn start(
    worker: *mut Worker,
    id: u32,
    width: u32,
    height: u32,
    pixels: *const u8,
    len: usize,
    row: Option<u32>,
) -> bool {
    let worker = unsafe { &mut *worker };
    if pixels.is_null() || len > isize::MAX as usize {
        return false;
    }
    let Some(mut job) = worker.slot.take() else {
        return false;
    };
    job.id = id;
    job.width = width;
    job.height = height;
    job.row = row;
    job.pixels.clear();
    job.pixels
        .extend_from_slice(unsafe { std::slice::from_raw_parts(pixels, len) });
    worker.submit.send(job).is_ok()
}

// SAFETY: worker as above. out is a writable pointer slot. Positive results
// borrow that many bytes until the next start or free. Zero means try again.
#[unsafe(no_mangle)]
unsafe extern "C" fn rex_saver_wait_v1(
    worker: *mut Worker,
    micros: u32,
    out: *mut *const u8,
) -> isize {
    let worker = unsafe { &mut *worker };
    if worker.slot.is_some() || out.is_null() {
        return -1;
    }
    match worker
        .results
        .recv_timeout(Duration::from_micros(micros.into()))
    {
        Ok(job) => {
            let result = worker.slot.insert(job);
            unsafe { *out = result.output.as_ptr() };
            result.output.len() as isize
        }
        Err(RecvTimeoutError::Timeout) => 0,
        Err(RecvTimeoutError::Disconnected) => -1,
    }
}

// SAFETY: take ownership exactly once. The reply channel holds one job, so
// even if Lua quit mid-upload the worker can finish before the library unloads.
#[unsafe(no_mangle)]
unsafe extern "C" fn rex_saver_free_v1(worker: *mut Worker) {
    let worker = unsafe { Box::from_raw(worker) };
    drop(worker.submit);
    let _ = worker.thread.join();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_job_and_no_borrow_of_the_input_after_start() {
        let worker = rex_saver_new_v1();
        assert!(!worker.is_null());
        let mut pixels = vec![11u8; 3 * 640 * 480];
        let mut expected = Vec::new();
        Encoder::default()
            .upload(&mut expected, 9, 640, 480, &pixels)
            .unwrap();
        let mut output = std::ptr::null();
        // SAFETY: the handle is used serially. The Vec stays live for each call
        // to start and we read only the length returned before reusing it.
        unsafe {
            assert!(rex_saver_start_v1(
                worker,
                9,
                640,
                480,
                pixels.as_ptr(),
                pixels.len()
            ));
            pixels.fill(0);
            assert!(!rex_saver_start_v1(
                worker,
                9,
                640,
                480,
                pixels.as_ptr(),
                pixels.len()
            ));
            let n = rex_saver_wait_v1(worker, 5_000_000, &mut output);
            assert_eq!(n, expected.len() as isize);
            assert_eq!(std::slice::from_raw_parts(output, n as usize), expected);
            assert!(rex_saver_start_v1(
                worker,
                9,
                640,
                480,
                pixels.as_ptr(),
                pixels.len()
            ));
            // Quitting with an outstanding job must not block on delivering the result.
            rex_saver_free_v1(worker);
        }
    }
}
