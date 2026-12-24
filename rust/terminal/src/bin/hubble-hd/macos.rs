//! A second root for the renderer in this folder: a static library that the
//! macOS screensaver links. See macos/README.md. `hubble-hd` doesn't use it.
#![cfg(target_os = "macos")]
// The saver shares whole modules with the terminal program and needs only
// part of each.
#![allow(dead_code)]
mod camera;
mod catalog;
mod config;
mod field;
mod galaxy;
mod gpu;
mod palette;
mod pass;
mod raster;
mod scene;
mod screen;
mod trace;

use config::Config;
use screen::Screen;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    panic::{AssertUnwindSafe, catch_unwind},
    ptr,
};

/// What the view holds. The names and types here match macos/hubble.h.
pub struct Hubble {
    screen: Option<Screen>,
    note: CString,
}

/// Run `f` without letting a panic reach the screensaver's host process.
fn guard<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| Err("the renderer panicked".to_owned()))
}

fn text(s: &str) -> CString {
    CString::new(s.replace('\0', " ")).unwrap_or_default()
}

/// # Safety
/// `layer` must be a `CAMetalLayer` and `options` a C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hubble_open(
    layer: *mut c_void,
    width: u32,
    height: u32,
    options: *const c_char,
) -> *mut Hubble {
    let opened = guard(|| {
        if layer.is_null() || options.is_null() {
            return Err("no layer or options".to_owned());
        }
        let options = unsafe { CStr::from_ptr(options) }
            .to_str()
            .map_err(|e| e.to_string())?;
        let args = ["scene=field"]
            .into_iter()
            .chain(options.split_whitespace());
        unsafe { Screen::open(layer, [width, height], Config::parse(args)?) }
    });
    let hubble = match opened {
        Ok(screen) => Hubble {
            note: text(screen.adapter()),
            screen: Some(screen),
        },
        Err(why) => Hubble {
            note: text(&why),
            screen: None,
        },
    };
    Box::into_raw(Box::new(hubble))
}

/// # Safety
/// `hubble` must come from `hubble_open` and not have been closed. The same
/// goes for every function below.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hubble_note(hubble: *const Hubble) -> *const c_char {
    unsafe { hubble.as_ref() }.map_or(ptr::null(), |h| h.note.as_ptr())
}

/// # Safety
/// See `hubble_note`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hubble_resize(hubble: *mut Hubble, width: u32, height: u32) {
    let hubble = unsafe { hubble.as_mut() };
    if let Some(hubble) = hubble {
        hubble.run(|screen| {
            screen.resize([width, height]);
            Ok(false)
        });
    }
}

/// # Safety
/// See `hubble_note`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hubble_draw(hubble: *mut Hubble, elapsed: f64) -> i32 {
    let hubble = unsafe { hubble.as_mut() };
    hubble.map_or(-1, |h| h.run(|screen| screen.draw(elapsed)))
}

/// # Safety
/// See `hubble_note`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hubble_close(hubble: *mut Hubble) {
    if !hubble.is_null() {
        let hubble = unsafe { Box::from_raw(hubble) };
        let _ = guard(|| {
            drop(hubble);
            Ok(())
        });
    }
}

impl Hubble {
    /// 1 for a frame shown, 0 for one skipped and -1 once the renderer has
    /// failed. A renderer that failed once isn't asked again.
    fn run(&mut self, f: impl FnOnce(&mut Screen) -> Result<bool, String>) -> i32 {
        let Some(screen) = &mut self.screen else {
            return -1;
        };
        match guard(|| f(screen)) {
            Ok(shown) => shown.into(),
            Err(why) => {
                self.note = text(&why);
                let screen = self.screen.take();
                // Dropping it could wait for a GPU that never finishes.
                std::mem::forget(screen);
                -1
            }
        }
    }
}
