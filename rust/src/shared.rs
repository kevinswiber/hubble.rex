//! Local Kitty transfers. Prepare a command in a private buffer, publish the
//! pixels just before sending it, then keep the lease until the reader unlinks
//! the name. Probe this path before use. It requires a shared POSIX namespace.
use crate::{Encoder, Image, channels, compress, invalid};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::io::{self, Read, Write};
use std::sync::{Mutex, MutexGuard, PoisonError};

pub const AVAILABLE: bool = cfg!(any(target_os = "macos", target_os = "linux"));

fn require_shared_memory() -> io::Result<()> {
    if !AVAILABLE {
        return Err(io::ErrorKind::Unsupported.into());
    }
    Ok(())
}

/// Names the reader may not have taken yet.
static PUBLISHED: Mutex<Option<Vec<String>>> = Mutex::new(Some(Vec::new()));

fn published() -> MutexGuard<'static, Option<Vec<String>>> {
    PUBLISHED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn forget(name: &str) {
    if let Some(names) = published().as_mut() {
        names.retain(|n| n != name);
    }
}

/// Permanently stop publication and remove every outstanding object.
/// Only for a process about to exit without unwinding.
pub fn abandon() {
    if let Some(names) = published().take() {
        for name in names {
            unlink(&name);
        }
    }
}

fn unlink(name: &str) {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    let _ = rustix::shm::unlink(name);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let _ = name;
}

/// No kernel object exists while an image is queued or being discarded.
#[must_use]
pub struct Prepared {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    name: String,
    pixels: Vec<u8>,
}

/// Dropping a lease cleans up a refused, interrupted or abandoned transfer.
#[must_use]
pub struct Lease(Option<String>);

impl Prepared {
    /// Buffer an upload of tightly packed RGB or RGBA, without placing it.
    pub fn upload(
        command: &mut Vec<u8>,
        id: u32,
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    ) -> io::Result<(Image, Self)> {
        let frame = Self::command(command, id, [width, height], pixels, false, None)?;
        Ok((Image { id, width, height }, frame))
    }

    /// Compress before publication. The object contains the zlib stream itself,
    /// with no PNG wrapper or Base64. Only its name travels through the PTY.
    pub fn upload_zlib(
        encoder: &mut Encoder,
        command: &mut Vec<u8>,
        id: u32,
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    ) -> io::Result<(Image, Self)> {
        let frame = Self::command(command, id, [width, height], pixels, false, Some(encoder))?;
        Ok((Image { id, width, height }, frame))
    }

    /// Prepare the same indexed PNG as [Encoder::upload_indexed_png].
    /// The object contains a complete PNG, including its dimensions and palette.
    pub fn upload_indexed_png(
        encoder: &mut Encoder,
        command: &mut Vec<u8>,
        id: u32,
        width: u32,
        height: u32,
        indices: Vec<u8>,
        palette: &[[u8; 3]],
    ) -> io::Result<(Image, Self)> {
        require_shared_memory()?;
        let image = encoder.indexed_png(id, width, height, &indices, palette)?;
        // Give the encoder the old index storage for its next scanlines.
        // The prepared upload owns the complete PNG until publication.
        let png = std::mem::replace(&mut encoder.png, indices);
        let frame = Self::payload(command, id, png, false, format_args!("f=100"))?;
        Ok((image, frame))
    }

    /// Buffer a one-pixel query. Require both a positive response and release.
    pub fn query(command: &mut Vec<u8>, id: u32) -> io::Result<Self> {
        Self::command(command, id, [1, 1], vec![0; 3], true, None)
    }

    /// Probe the compressed transfer separately from raw shared memory.
    pub fn query_zlib(command: &mut Vec<u8>, id: u32) -> io::Result<Self> {
        Self::command(
            command,
            id,
            [1, 1],
            vec![0; 3],
            true,
            Some(&mut Encoder::default()),
        )
    }

    /// Query this exact combination of indexed PNG and shared memory.
    pub fn query_indexed_png(command: &mut Vec<u8>, id: u32) -> io::Result<Self> {
        require_shared_memory()?;
        let mut encoder = Encoder::default();
        encoder.indexed_png(id, 1, 1, &[0], &[[0; 3]])?;
        Self::payload(command, id, encoder.png, true, format_args!("f=100"))
    }

    fn command(
        out: &mut Vec<u8>,
        id: u32,
        [width, height]: [u32; 2],
        mut pixels: Vec<u8>,
        query: bool,
        encoder: Option<&mut Encoder>,
    ) -> io::Result<Self> {
        require_shared_memory()?;
        let bits = 8 * channels(id, width, height, pixels.len())?;
        // f describes decoded pixels. S must cover exactly the bytes to read,
        // even when the OS rounds the allocation up to a page boundary.
        let encoding = if let Some(encoder) = encoder {
            let data = compress(&mut encoder.compressor, &mut encoder.scratch, &pixels)?;
            pixels.clear();
            pixels.extend_from_slice(data);
            ",o=z"
        } else {
            ""
        };
        Self::payload(
            out,
            id,
            pixels,
            query,
            format_args!("f={bits},s={width},v={height}{encoding}"),
        )
    }

    fn payload(
        out: &mut Vec<u8>,
        id: u32,
        pixels: Vec<u8>,
        query: bool,
        format: std::fmt::Arguments<'_>,
    ) -> io::Result<Self> {
        let size = u32::try_from(pixels.len()).map_err(|_| invalid())?;
        // 96 random bits in 29 characters including the slash, within Darwin's limit.
        let mut nonce = [0; 16];
        std::fs::File::open("/dev/urandom")?.read_exact(&mut nonce[4..])?;
        let name = format!("/kgp-{:024x}", u128::from_be_bytes(nonce));
        let (action, quiet) = if query { ('q', 0) } else { ('t', 2) };
        write!(
            out,
            "\x1b_Ga={action},i={id},t=s,S={size},{format},q={quiet};{}\x1b\\",
            STANDARD.encode(&name)
        )?;
        Ok(Self {
            #[cfg(any(target_os = "macos", target_os = "linux"))]
            name,
            pixels,
        })
    }

    /// Stored payload bytes, after optional compression and before page rounding.
    pub fn pixel_bytes(&self) -> usize {
        self.pixels.len()
    }

    /// Only send the buffered command after this succeeds.
    pub fn publish(self) -> io::Result<Lease> {
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            use rustix::shm::{self, Mode, OFlags};
            // Forced shutdown must see the name as soon as the object exists.
            let mut registry = published();
            let names = registry.as_mut().ok_or(io::ErrorKind::Interrupted)?;
            let fd = shm::open(
                self.name.as_str(),
                OFlags::CREATE | OFlags::EXCL | OFlags::RDWR,
                Mode::RUSR | Mode::WUSR,
            )?;
            names.push(self.name.clone());
            drop(registry);
            let lease = Lease(Some(self.name));
            // On Linux use ordinary writes so a full /dev/shm returns an error.
            #[cfg(target_os = "linux")]
            std::fs::File::from(fd).write_all(&self.pixels)?;
            #[cfg(target_os = "macos")]
            {
                use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};
                use std::ptr;
                let len = self.pixels.len();
                rustix::fs::ftruncate(&fd, len as u64)?;
                // SAFETY: The new private object is sized to the nonempty slice.
                // No name has been sent. The fresh writable mapping cannot
                // overlap the Vec. No pointer escapes the copy and unmap.
                unsafe {
                    let dst = mmap(
                        ptr::null_mut(),
                        len,
                        ProtFlags::WRITE | ProtFlags::READ,
                        MapFlags::SHARED,
                        &fd,
                        0,
                    )?;
                    ptr::copy_nonoverlapping(self.pixels.as_ptr(), dst.cast(), len);
                    munmap(dst, len)?;
                }
            }
            Ok(lease)
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        Err(io::ErrorKind::Unsupported.into())
    }
}

impl Lease {
    /// An unlink allows another send. It says nothing about presentation.
    pub fn released(&mut self) -> io::Result<bool> {
        let Some(name) = &self.0 else { return Ok(true) };
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            use rustix::shm::{self, Mode, OFlags};
            match shm::open(name.as_str(), OFlags::RDONLY, Mode::empty()) {
                Ok(_) => Ok(false),
                Err(rustix::io::Errno::NOENT) => {
                    forget(name);
                    self.0 = None;
                    Ok(true)
                }
                Err(err) => Err(err.into()),
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = name;
            Err(io::ErrorKind::Unsupported.into())
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(name) = &self.0 {
            unlink(name);
            forget(name);
        }
    }
}
