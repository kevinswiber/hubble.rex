//! Power source of the host running the animation, independent of its viewers.

/// None means the source is unknown, unsupported, or a UPS.
#[cfg(target_os = "macos")]
pub fn on_battery() -> Option<bool> {
    use std::ffi::{CStr, c_char, c_void};
    type Ref = *const c_void;
    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPSCopyPowerSourcesInfo() -> Ref;
        fn IOPSGetProvidingPowerSourceType(snapshot: Ref) -> Ref;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringGetCString(s: Ref, buf: *mut c_char, len: isize, encoding: u32) -> u8;
        fn CFRelease(object: Ref);
    }
    const UTF8: u32 = 0x08000100;
    let mut buf = [0u8; 32];
    // SAFETY: the snapshot owns the borrowed source string. Copy it into
    // the bounded buffer before releasing our only reference to the snapshot.
    let copied = unsafe {
        let snapshot = IOPSCopyPowerSourcesInfo();
        if snapshot.is_null() {
            return None;
        }
        let source = IOPSGetProvidingPowerSourceType(snapshot);
        let ok = !source.is_null()
            && CFStringGetCString(source, buf.as_mut_ptr().cast(), buf.len() as isize, UTF8) != 0;
        CFRelease(snapshot);
        ok
    };
    if !copied {
        return None;
    }
    match CStr::from_bytes_until_nul(&buf).ok()?.to_bytes() {
        b"Battery Power" => Some(true),
        b"AC Power" => Some(false),
        _ => None,
    }
}

#[cfg(windows)]
pub fn on_battery() -> Option<bool> {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut state = SYSTEM_POWER_STATUS::default();
    // SAFETY: state is writable for the duration of the synchronous call.
    if unsafe { GetSystemPowerStatus(&mut state) } == 0 {
        return None;
    }
    match state.ACLineStatus {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn on_battery() -> Option<bool> {
    None
}
